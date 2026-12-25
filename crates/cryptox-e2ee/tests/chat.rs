//! Переписка двух аккаунтов и попытки сервера в нее вмешаться.

#![allow(clippy::unwrap_used)]

use cryptox_e2ee::{
    AccountKeys, ChatKey, ChatKeyRing, E2eeError, KeyChain, NewMessage, create_chat_key,
    disproves_peer, first_private_version, new_media_key, open_chat_key, open_media_chunk,
    open_message, open_private_data, seal_media_chunk, seal_message, seal_private_data,
    verify_public_keys,
};
use cryptox_proto::{
    ChatKeyProto, EncryptedEnvelope, PublicKeyBundle, PublicKeyChainProto, TenantId,
};

const NOW: u64 = 1_790_000_000_000;

struct Pair {
    anna: AccountKeys,
    boris: AccountKeys,
    key: ChatKey,
    boris_key: ChatKey,
    record: ChatKeyProto,
}

fn pair() -> Pair {
    let tenant = TenantId::from_parts(NOW, [7; 10]);
    let anna = AccountKeys::generate(tenant, "anna", NOW).unwrap();
    let boris = AccountKeys::generate(tenant, "boris", NOW).unwrap();
    let (record, key) = create_chat_key(&anna, boris.public(), 1, NOW).unwrap();
    let boris_key = open_chat_key(&boris, anna.chain(), &record).unwrap();
    Pair {
        anna,
        boris,
        key,
        boris_key,
        record,
    }
}

fn seal(from: &AccountKeys, key: &ChatKey, text: &str) -> EncryptedEnvelope {
    let message = NewMessage {
        payload: text.as_bytes(),
        media_ids: Vec::new(),
    };
    seal_message(from, key, message, None, NOW).unwrap()
}

#[test]
fn both_sides_and_a_new_device_read_the_chat() {
    let p = pair();
    let hello = seal(&p.anna, &p.key, "Привет");
    let reply = seal(&p.boris, &p.boris_key, "И тебе");
    assert!(
        !hello
            .ciphertext
            .windows(12)
            .any(|w| w == "Привет".as_bytes())
    );
    assert_eq!(
        open_message(&p.boris_key, &hello).unwrap(),
        "Привет".as_bytes()
    );

    // Новое устройство знает только главный секрет и то, что отдал сервер
    let phone = AccountKeys::restore(p.anna.master_secret(), p.anna.chain(), &[]).unwrap();
    let phone_key = open_chat_key(&phone, p.boris.chain(), &p.record).unwrap();
    for (envelope, text) in [(&hello, "Привет"), (&reply, "И тебе")] {
        assert_eq!(open_message(&phone_key, envelope).unwrap(), text.as_bytes());
    }
}

#[test]
fn the_length_of_a_short_text_is_hidden() {
    let p = pair();
    let short = seal(&p.anna, &p.key, "да");
    let long = seal(&p.anna, &p.key, "нет, завтра не смогу, давай в четверг");
    assert_eq!(short.ciphertext.len(), long.ciphertext.len());
}

#[test]
fn edits_keep_the_message_and_change_the_revision() {
    let p = pair();
    let first = seal(&p.anna, &p.key, "опечатка");
    let message = NewMessage {
        payload: "исправлено".as_bytes(),
        media_ids: Vec::new(),
    };
    let edited = seal_message(&p.anna, &p.key, message, Some(&first), NOW + 5).unwrap();
    assert_eq!(edited.message_id, first.message_id);
    assert_eq!(edited.revision, 1);
    let read = open_message(&p.boris_key, &edited).unwrap();
    assert_eq!(read, "исправлено".as_bytes());
}

#[test]
fn every_change_made_by_the_server_is_noticed() {
    let p = pair();
    let good = seal(&p.anna, &p.key, "Перевод 100");
    let tampered: [fn(&mut EncryptedEnvelope); 7] = [
        |e| e.ciphertext[0] ^= 1,
        |e| e.nonce[0] ^= 1,
        |e| e.message_id[15] ^= 1,
        |e| e.revision = 1,
        |e| e.media_ids.push(vec![1; 16]),
        |e| e.ed25519_signature[0] ^= 1,
        |e| e.key_epoch = 2,
    ];
    for change in tampered {
        let mut bad = good.clone();
        change(&mut bad);
        assert!(open_message(&p.boris_key, &bad).is_err());
    }
    // Сообщение нельзя выдать за написанное собеседником
    let mut forged = good.clone();
    forged.sender_user_id = p.boris.public().user_id.clone();
    assert_eq!(open_message(&p.key, &forged), Err(E2eeError::BadSignature));
}

#[test]
fn the_server_cannot_replace_keys() {
    let p = pair();
    let tenant = TenantId::from_slice(&p.anna.public().tenant_id).unwrap();
    let fake = AccountKeys::generate(tenant, "boris", NOW).unwrap();

    // Чужие ключи под именем и номером Бориса без его подписи не проходят
    let mixed = PublicKeyBundle {
        sealing_public_key: fake.public().sealing_public_key.clone(),
        ..p.boris.public().clone()
    };
    assert_eq!(verify_public_keys(&mixed), Err(E2eeError::UntrustedKeys));
    assert!(create_chat_key(&p.anna, &mixed, 1, NOW).is_err());

    // Ключ чата от постороннего и ключ, выданный на подмененные ключи, не открываются
    let (stranger, _) = create_chat_key(&fake, p.anna.public(), 1, NOW).unwrap();
    assert!(open_chat_key(&p.anna, p.boris.chain(), &stranger).is_err());
    let (good, _) = create_chat_key(&p.boris, p.anna.public(), 1, NOW).unwrap();
    let mut renumbered = good.clone();
    renumbered.epoch = 2;
    assert!(open_chat_key(&p.anna, p.boris.chain(), &renumbered).is_err());
    assert!(open_chat_key(&p.anna, fake.chain(), &good).is_err());
}

#[test]
fn chats_and_strangers_are_isolated() {
    let p = pair();
    let tenant = TenantId::from_slice(&p.anna.public().tenant_id).unwrap();
    let vera = AccountKeys::generate(tenant, "vera", NOW).unwrap();
    let (record, _) = create_chat_key(&p.anna, p.boris.public(), 1, NOW).unwrap();
    assert!(open_chat_key(&vera, p.anna.chain(), &record).is_err());

    let (_, other_chat) = create_chat_key(&p.anna, vera.public(), 1, NOW).unwrap();
    let hello = seal(&p.anna, &p.key, "Борису");
    assert!(open_message(&other_chat, &hello).is_err());

    let other_company =
        AccountKeys::generate(TenantId::from_parts(NOW, [8; 10]), "gleb", NOW).unwrap();
    assert!(create_chat_key(&p.anna, other_company.public(), 1, NOW).is_err());
}

#[test]
fn media_chunks_cannot_be_moved_or_changed() {
    let (key, id) = (new_media_key(), [3u8; 16]);
    let sealed = seal_media_chunk(&key, &id, 4, b"photo").unwrap();
    assert_eq!(open_media_chunk(&key, &id, 4, &sealed).unwrap(), b"photo");
    assert!(open_media_chunk(&key, &id, 5, &sealed).is_err());
    assert!(open_media_chunk(&key, &[4; 16], 4, &sealed).is_err());
    assert!(open_media_chunk(&new_media_key(), &id, 4, &sealed).is_err());
    assert!(open_media_chunk(&key, &id, 4, &sealed[..10]).is_err());
}

#[test]
fn private_data_opens_only_for_its_owner_and_version() {
    let p = pair();
    let blob = seal_private_data(&p.anna, 3, b"pins").unwrap();
    let owner = p.anna.public();
    assert_eq!(blob.tenant_id, owner.tenant_id);
    assert_eq!(blob.user_id, owner.user_id);
    assert_eq!(blob.vault_version, 3);
    assert_eq!(*open_private_data(&p.anna, &blob).unwrap(), b"pins");
    assert!(open_private_data(&p.boris, &blob).is_err());
    let mut rolled = blob;
    rolled.vault_version = 4;
    assert!(open_private_data(&p.anna, &rolled).is_err());
}

#[test]
fn private_data_of_new_keys_always_has_a_greater_number() {
    assert_eq!(first_private_version(1), 1);
    for version in 1..1_000 {
        assert!(first_private_version(version + 1) > first_private_version(version) + 1_000_000);
    }
    assert!(u32::try_from(first_private_version(1_000)).is_ok());
}

/// Новому устройству сервер не показал запомненные ключи и подсунул чужие. Выдает его ключ чата,
/// который владелец подписал для настоящего собеседника.
#[test]
fn own_chat_keys_expose_a_substituted_peer() {
    let p = pair();
    let tenant = TenantId::from_parts(NOW, [7; 10]);
    let fake = AccountKeys::generate(tenant, "boris", NOW).unwrap();
    assert!(disproves_peer(&p.anna, fake.chain(), &p.record));
    // Сброс пароля этого не меняет
    let anna = p.anna.rotate().unwrap();
    assert!(disproves_peer(&anna, fake.chain(), &p.record));

    // Настоящий собеседник, в том числе сменивший ключи, подозрений не вызывает
    assert!(!disproves_peer(&anna, p.boris.chain(), &p.record));
    let renewed = p.boris.rotate().unwrap();
    assert!(!disproves_peer(&anna, renewed.chain(), &p.record));
    // Чужая или испорченная запись ничего не доказывает, иначе ею можно было бы закрыть чат
    let (theirs, _) = create_chat_key(&p.boris, anna.public(), 2, NOW).unwrap();
    assert!(!disproves_peer(&anna, fake.chain(), &theirs));
    let mut forged = p.record.clone();
    forged.signature[0] ^= 1;
    assert!(!disproves_peer(&anna, fake.chain(), &forged));
}

/// Аккаунт на другом устройстве: только главный секрет и данные сервера.
fn reopened(keys: &AccountKeys) -> AccountKeys {
    let chain = KeyChain::verify(&keys.chain().to_proto()).unwrap();
    AccountKeys::restore(keys.master_secret(), &chain, keys.previous_masters()).unwrap()
}

#[test]
fn new_account_keys_keep_history_and_lock_the_thief_out() {
    let p = pair();
    let old_message = seal(&p.anna, &p.key, "до взлома");
    let pins = seal_private_data(&p.anna, 1, b"pins").unwrap();
    // Две смены подряд: каждый секрет открывает предыдущий
    let anna = reopened(&p.anna.rotate().unwrap().rotate().unwrap());
    assert_eq!(anna.public().key_version, 3);
    assert!(open_private_data(&anna, &pins).is_err());

    let mut mine = ChatKeyRing::default();
    mine.add(&anna, p.boris.chain(), &p.record).unwrap();
    let read = open_message(mine.get(1).unwrap(), &old_message).unwrap();
    assert_eq!(read, "до взлома".as_bytes());
    // Прежний ключ чата знает вор, поэтому писать им нельзя
    assert!(mine.active(&anna, p.boris.chain()).is_none());
    let message = NewMessage {
        payload: b"no",
        media_ids: Vec::new(),
    };
    assert!(seal_message(&anna, mine.get(1).unwrap(), message, None, NOW).is_err());

    let (record, _) = create_chat_key(&anna, p.boris.public(), 2, NOW).unwrap();
    mine.add(&anna, p.boris.chain(), &record).unwrap();
    assert_eq!(mine.latest_epoch(), 2);
    let fresh = seal(&anna, mine.active(&anna, p.boris.chain()).unwrap(), "после");
    let mut theirs = ChatKeyRing::default();
    theirs.add(&p.boris, anna.chain(), &p.record).unwrap();
    theirs.add(&p.boris, anna.chain(), &record).unwrap();
    assert_eq!(
        open_message(theirs.get(2).unwrap(), &fresh).unwrap(),
        "после".as_bytes()
    );

    // Вор с прежним секретом не открывает новый ключ и не может навязать свой
    assert!(open_chat_key(&p.anna, p.boris.chain(), &record).is_err());
    let (stolen, _) = create_chat_key(&p.anna, p.boris.public(), 3, NOW).unwrap();
    assert_eq!(
        theirs.add(&p.boris, anna.chain(), &stolen),
        Err(E2eeError::UntrustedKeys)
    );
}

#[test]
fn only_the_owner_can_hand_the_account_over() {
    let p = pair();
    let tenant = TenantId::from_slice(&p.anna.public().tenant_id).unwrap();
    let mut chain = p.anna.rotate().unwrap().chain().to_proto();
    assert!(KeyChain::verify(&chain).is_ok());
    let rollback = PublicKeyChainProto {
        versions: vec![chain.versions[1].clone()],
    };
    assert!(KeyChain::verify(&rollback).is_err());
    assert!(KeyChain::verify(&PublicKeyChainProto::default()).is_err());

    // Сервер приписывает к цепочке ключи постороннего
    let stranger = AccountKeys::generate(tenant, "anna", NOW).unwrap();
    let foreign = stranger.rotate().unwrap().public().clone();
    chain.versions[1] = PublicKeyBundle {
        handover_signature: chain.versions[1].handover_signature.clone(),
        ..foreign
    };
    assert!(KeyChain::verify(&chain).is_err());
    chain.versions[1].handover_signature.clear();
    assert!(KeyChain::verify(&chain).is_err());
}

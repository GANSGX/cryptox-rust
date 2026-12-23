//! Переписка двух аккаунтов и попытки сервера в нее вмешаться.

#![allow(clippy::unwrap_used)]

use cryptox_e2ee::{
    AccountKeys, ChatKey, E2eeError, NewMessage, create_chat_key, new_media_key, open_chat_key,
    open_media_chunk, open_message, open_private_data, safety_code, seal_media_chunk, seal_message,
    seal_private_data, verify_public_keys,
};
use cryptox_proto::{EncryptedEnvelope, PublicKeyBundle, TenantId};

const NOW: u64 = 1_790_000_000_000;

struct Pair {
    anna: AccountKeys,
    boris: AccountKeys,
    key: ChatKey,
    boris_key: ChatKey,
}

fn pair() -> Pair {
    let tenant = TenantId::from_parts(NOW, [7; 10]);
    let anna = AccountKeys::generate(tenant, "anna", NOW);
    let boris = AccountKeys::generate(tenant, "boris", NOW);
    let (record, key) = create_chat_key(&anna, boris.public(), 1, NOW).unwrap();
    let boris_key = open_chat_key(&boris, anna.public(), &record).unwrap();
    Pair {
        anna,
        boris,
        key,
        boris_key,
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
        open_message(&p.boris, p.anna.public(), &p.boris_key, &hello).unwrap(),
        "Привет".as_bytes()
    );

    // Новое устройство знает только главный секрет и то, что отдал сервер
    let (record, _) = create_chat_key(&p.boris, p.anna.public(), 2, NOW).unwrap();
    let phone = AccountKeys::restore(p.anna.master_secret(), p.anna.public()).unwrap();
    assert!(open_chat_key(&phone, p.boris.public(), &record).is_ok());
    for (envelope, text) in [(&hello, "Привет"), (&reply, "И тебе")] {
        assert_eq!(
            open_message(&phone, p.boris.public(), &p.key, envelope).unwrap(),
            text.as_bytes()
        );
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
    let read = open_message(&p.boris, p.anna.public(), &p.boris_key, &edited).unwrap();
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
        assert!(open_message(&p.boris, p.anna.public(), &p.boris_key, &bad).is_err());
    }
    // Сообщение нельзя выдать за написанное собеседником
    let mut forged = good.clone();
    forged.sender_user_id = p.boris.public().user_id.clone();
    assert_eq!(
        open_message(&p.anna, p.boris.public(), &p.key, &forged),
        Err(E2eeError::BadSignature)
    );
}

#[test]
fn the_server_cannot_replace_keys() {
    let p = pair();
    let tenant = TenantId::from_slice(&p.anna.public().tenant_id).unwrap();
    let fake = AccountKeys::generate(tenant, "boris", NOW);

    // Чужие ключи под именем и номером Бориса без его подписи не проходят
    let mixed = PublicKeyBundle {
        sealing_public_key: fake.public().sealing_public_key.clone(),
        ..p.boris.public().clone()
    };
    assert_eq!(verify_public_keys(&mixed), Err(E2eeError::UntrustedKeys));
    assert!(create_chat_key(&p.anna, &mixed, 1, NOW).is_err());

    // Ключ чата от постороннего и ключ, выданный на подмененные ключи, не открываются
    let (stranger, _) = create_chat_key(&fake, p.anna.public(), 1, NOW).unwrap();
    assert!(open_chat_key(&p.anna, p.boris.public(), &stranger).is_err());
    let (good, _) = create_chat_key(&p.boris, p.anna.public(), 1, NOW).unwrap();
    let mut renumbered = good.clone();
    renumbered.epoch = 2;
    assert!(open_chat_key(&p.anna, p.boris.public(), &renumbered).is_err());
    assert!(open_chat_key(&p.anna, fake.public(), &good).is_err());

    // Полностью поддельный аккаунт меняет код безопасности
    let real = safety_code(p.anna.public(), p.boris.public());
    assert_eq!(real, safety_code(p.boris.public(), p.anna.public()));
    assert_ne!(real, safety_code(p.anna.public(), fake.public()));
    assert_eq!(real.split(' ').count(), 12);
}

#[test]
fn chats_and_strangers_are_isolated() {
    let p = pair();
    let tenant = TenantId::from_slice(&p.anna.public().tenant_id).unwrap();
    let vera = AccountKeys::generate(tenant, "vera", NOW);
    let (record, _) = create_chat_key(&p.anna, p.boris.public(), 1, NOW).unwrap();
    assert!(open_chat_key(&vera, p.anna.public(), &record).is_err());

    let (_, other_chat) = create_chat_key(&p.anna, vera.public(), 1, NOW).unwrap();
    let hello = seal(&p.anna, &p.key, "Борису");
    assert!(open_message(&p.anna, vera.public(), &other_chat, &hello).is_err());

    let other_company = AccountKeys::generate(TenantId::from_parts(NOW, [8; 10]), "gleb", NOW);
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
    assert_eq!(*open_private_data(&p.anna, &blob).unwrap(), b"pins");
    assert!(open_private_data(&p.boris, &blob).is_err());
    let mut rolled = blob;
    rolled.vault_version = 4;
    assert!(open_private_data(&p.anna, &rolled).is_err());
}

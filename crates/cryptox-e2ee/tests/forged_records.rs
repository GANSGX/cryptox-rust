//! Записи с настоящей подписью, но неверным содержимым. Подпись доказывает, кто написал запись,
//! а не то, что она правильная: владелец ключа сам может быть злоумышленником.

#![allow(clippy::unwrap_used)]

use cryptox_e2ee::{
    AccountKeys, E2eeError, NewMessage, create_chat_key, open_chat_key, open_message, seal_message,
    verify_handover, verify_message_signature, verify_public_keys,
};
use cryptox_proto::{EncryptedEnvelope, PublicKeyBundle, TenantId, UserId};
use ed25519_dalek::{Signer, SigningKey};

const NOW: u64 = 1_790_000_000_000;

fn tenant() -> TenantId {
    TenantId::from_parts(NOW, [7; 10])
}

/// Человек, который подписывает что угодно, минуя проверки приложения.
struct Cheater {
    signing: SigningKey,
    keys: PublicKeyBundle,
}

impl Cheater {
    fn new(seed: u8) -> Self {
        let signing = SigningKey::from_bytes(&[seed; 32]);
        let honest = AccountKeys::generate(tenant(), "anna", NOW).unwrap();
        let keys = PublicKeyBundle {
            user_id: UserId::from_parts(NOW, [1; 10]).to_vec(),
            ed25519_verifying_key: signing.verifying_key().to_bytes().to_vec(),
            ..honest.public().clone()
        };
        let mut cheater = Self { signing, keys };
        cheater.keys = cheater.signed(|_| ());
        cheater
    }

    fn sign(&self, bytes: &[u8]) -> Vec<u8> {
        self.signing.sign(bytes).to_bytes().to_vec()
    }

    /// Свои открытые ключи с правкой и верной подписью под ней.
    fn signed(&self, change: impl FnOnce(&mut PublicKeyBundle)) -> PublicKeyBundle {
        let mut keys = self.keys.clone();
        change(&mut keys);
        keys.self_signature = self.sign(&keys.canonical_signing_bytes());
        keys
    }
}

#[test]
fn a_valid_signature_does_not_excuse_malformed_keys() {
    let cheater = Cheater::new(1);
    assert!(verify_public_keys(&cheater.keys).is_ok());
    let malformed: [fn(&mut PublicKeyBundle); 4] = [
        |keys| keys.sealing_public_key.truncate(5),
        |keys| keys.sealing_public_key.push(0),
        |keys| keys.key_version = 0,
        |keys| keys.user_id.clear(),
    ];
    for change in malformed {
        assert!(verify_public_keys(&cheater.signed(change)).is_err());
    }
}

#[test]
fn a_handover_keeps_the_person_and_the_order() {
    let (old, new) = (Cheater::new(1), Cheater::new(2));
    let handed_over = |change: fn(&mut PublicKeyBundle)| {
        let mut keys = new.signed(|keys| {
            keys.key_version = 2;
            change(keys);
        });
        keys.handover_signature = old.sign(&keys.canonical_handover_bytes());
        verify_handover(&old.keys, &keys)
    };
    assert_eq!(handed_over(|_| ()), Ok(()));
    let changes: [fn(&mut PublicKeyBundle); 5] = [
        |keys| keys.tenant_id = TenantId::from_parts(NOW, [8; 10]).to_vec(),
        |keys| keys.user_id = UserId::from_parts(NOW, [2; 10]).to_vec(),
        |keys| keys.username = "boris".into(),
        |keys| keys.key_version = 1,
        |keys| keys.key_version = 3,
    ];
    for change in changes {
        assert_eq!(handed_over(change), Err(E2eeError::UntrustedKeys));
    }
}

#[test]
fn a_message_is_tied_to_its_author_and_company() {
    let cheater = Cheater::new(1);
    let verify = |change: fn(&mut EncryptedEnvelope)| {
        let mut envelope = EncryptedEnvelope {
            tenant_id: cheater.keys.tenant_id.clone(),
            sender_user_id: cheater.keys.user_id.clone(),
            ..EncryptedEnvelope::default()
        };
        change(&mut envelope);
        envelope.ed25519_signature = cheater.sign(&envelope.canonical_signing_bytes());
        verify_message_signature(&cheater.keys, &envelope)
    };
    assert_eq!(verify(|_| ()), Ok(()));
    let foreign: [fn(&mut EncryptedEnvelope); 2] = [
        |e| e.tenant_id = TenantId::from_parts(NOW, [8; 10]).to_vec(),
        |e| e.sender_user_id = UserId::from_parts(NOW, [2; 10]).to_vec(),
    ];
    for change in foreign {
        assert_eq!(verify(change), Err(E2eeError::BadSignature));
    }
}

#[test]
fn chat_records_carry_exactly_what_the_server_needs() {
    let anna = AccountKeys::generate(tenant(), "anna", NOW).unwrap();
    let boris = AccountKeys::generate(tenant(), "boris", NOW).unwrap();
    assert_eq!(anna.public().username, "anna");

    // Нумерация ключей чата начинается с единицы
    let (zero, _) = create_chat_key(&anna, boris.public(), 0, NOW).unwrap();
    assert!(open_chat_key(&boris, anna.chain(), &zero).is_err());

    let (record, key) = create_chat_key(&anna, boris.public(), 1, NOW).unwrap();
    assert_eq!(key.created_at_ms(), NOW);
    // Порядок участников один, кто бы ни создал ключ: он входит в подпись
    assert!(record.members[0].user_id < record.members[1].user_id);
    let (theirs, _) = create_chat_key(&boris, anna.public(), 1, NOW).unwrap();
    assert!(theirs.members[0].user_id < theirs.members[1].user_id);

    // По этим номерам сервер удаляет файлы вместе с сообщением
    let media_ids = vec![vec![5; 16], vec![6; 16]];
    let message = NewMessage {
        payload: b"photo",
        media_ids: media_ids.clone(),
    };
    let envelope = seal_message(&anna, &key, message, None, NOW).unwrap();
    assert_eq!(envelope.media_ids, media_ids);

    // Чужой чат и чужой номер ключа отсекаются раньше, чем проверяется подпись
    let boris_key = open_chat_key(&boris, anna.chain(), &record).unwrap();
    let misplaced: [fn(&mut EncryptedEnvelope); 2] =
        [|e| e.channel_id[15] ^= 1, |e| e.key_epoch = 2];
    for change in misplaced {
        let mut bad = envelope.clone();
        change(&mut bad);
        assert_eq!(
            open_message(&boris_key, &bad),
            Err(E2eeError::Undecryptable)
        );
    }
}

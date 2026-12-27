//! «Избранное»: чат человека с самим собой.

#![allow(clippy::unwrap_used)]

use cryptox_e2ee::{
    AccountKeys, ChatKeyRing, E2eeError, NewMessage, create_chat_key, open_chat_key, open_message,
    seal_message, verify_chat_key_record,
};
use cryptox_proto::{ChatKeyProto, TenantId};

const NOW: u64 = 1_790_000_000_000;

fn person(name: &str) -> AccountKeys {
    AccountKeys::generate(TenantId::from_parts(NOW, [7; 10]), name, NOW).unwrap()
}

#[test]
fn only_the_owner_reads_saved_messages_even_after_the_keys_change() {
    let anna = person("anna");
    let (record, key) = create_chat_key(&anna, anna.public(), 1, NOW).unwrap();
    let message = NewMessage {
        payload: b"note",
        media_ids: Vec::new(),
    };
    let note = seal_message(&anna, &key, message, None, NOW).unwrap();

    // Новые ключи после сброса пароля открывают прежние записи
    let renewed = anna.rotate().unwrap();
    let mut ring = ChatKeyRing::default();
    ring.add(&renewed, renewed.chain(), &record).unwrap();
    assert_eq!(open_message(ring.get(1).unwrap(), &note).unwrap(), b"note");
    assert!(ring.active(&renewed, renewed.chain()).is_none());

    let boris = person("boris");
    assert!(open_chat_key(&boris, anna.chain(), &record).is_err());
    assert!(open_chat_key(&boris, boris.chain(), &record).is_err());
}

#[test]
fn nobody_else_can_put_a_key_into_saved_messages() {
    let (anna, boris) = (person("anna"), person("boris"));
    let check =
        |record: &ChatKeyProto| verify_chat_key_record(anna.public(), anna.public(), record);
    let (own, _) = create_chat_key(&anna, anna.public(), 1, NOW).unwrap();
    assert_eq!(check(&own), Ok(()));

    // Ключ обычного чата, собственный чат другого человека и чужая подпись
    let (shared, _) = create_chat_key(&boris, anna.public(), 1, NOW).unwrap();
    let (foreign, _) = create_chat_key(&boris, boris.public(), 1, NOW).unwrap();
    let mut forged = own.clone();
    forged.signature = foreign.signature.clone();
    for record in [shared, foreign, forged] {
        assert!(check(&record).is_err());
    }
    let mut renamed = own;
    renamed.creator_user_id = boris.public().user_id.clone();
    assert_eq!(check(&renamed), Err(E2eeError::UntrustedKeys));
}

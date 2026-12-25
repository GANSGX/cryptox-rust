use super::{NOW, person};
use crate::{
    Account,
    chat::{PeerIdentity, SecureChat, describe_envelope},
};

/// Чат, в котором ключ уже принят сервером и открыт обоими.
fn chat_between(one: &Account, other: &Account) -> (SecureChat, SecureChat) {
    let mut ours = SecureChat::new(&other.key_chain()).unwrap();
    let mut theirs = SecureChat::new(&one.key_chain()).unwrap();
    let record = ours.next_key(one, NOW).unwrap();
    ours.add_key(one, &record).unwrap();
    theirs.add_key(other, &record).unwrap();
    (ours, theirs)
}

#[test]
fn two_people_exchange_and_edit_messages() {
    let (anna, boris) = (person("anna"), person("boris"));
    let (ours, theirs) = chat_between(&anna, &boris);
    assert!(ours.has_key(1) && !ours.has_key(2));
    assert!((ours.key_age_ms(&anna, NOW + 5.0) - 5.0).abs() < f64::EPSILON);

    let sent = ours.seal(&anna, b"hello", &[1; 32], None, NOW).unwrap();
    assert_eq!(theirs.open(&sent).unwrap(), b"hello");
    let info = describe_envelope(&sent).unwrap();
    assert_eq!(info.sender_user_id, theirs.peer_user_id());
    assert_eq!((info.key_epoch, info.revision), (1, 0));

    let edited = ours
        .seal(&anna, b"bye", &[], Some(sent.clone()), NOW + 1.0)
        .unwrap();
    let edited_info = describe_envelope(&edited).unwrap();
    assert_eq!(edited_info.message_id, info.message_id);
    assert_eq!(edited_info.revision, 1);
    assert_eq!(theirs.open(&edited).unwrap(), b"bye");
}

#[test]
fn nothing_is_sent_or_opened_without_a_chat_key() {
    let (anna, boris) = (person("anna"), person("boris"));
    let empty = SecureChat::new(&boris.key_chain()).unwrap();
    assert!(empty.key_age_ms(&anna, NOW).is_infinite());
    assert!(empty.seal(&anna, b"hello", &[], None, NOW).is_err());

    let (ours, _) = chat_between(&anna, &boris);
    let sent = ours.seal(&anna, b"hello", &[], None, NOW).unwrap();
    assert!(empty.open(&sent).is_err());
    assert!(ours.open(b"junk").is_err());
    assert!(ours.seal(&anna, b"hello", &[1; 15], None, NOW).is_err());
    let junk = Some(b"junk".to_vec());
    assert!(ours.seal(&anna, b"hello", &[], junk, NOW).is_err());
}

#[test]
fn a_substituted_peer_is_noticed() {
    let (anna, boris, fake) = (person("anna"), person("boris"), person("boris"));
    let mut chat = SecureChat::new(&boris.key_chain()).unwrap();
    assert_eq!(chat.peer_username(), "boris");
    let rotated = boris.rotate().unwrap();
    chat.update_peer(&rotated.key_chain()).unwrap();
    assert!(chat.update_peer(&fake.key_chain()).is_err());
    assert!(chat.update_peer(b"junk").is_err());

    // Анна создала ключ для настоящего Бориса, а сервер показывает ей другого
    let record = chat.next_key(&anna, NOW).unwrap();
    assert!(!chat.disproves_peer(&anna, &record));
    let mut deceived = SecureChat::new(&fake.key_chain()).unwrap();
    assert!(deceived.disproves_peer(&anna, &record));
    assert!(deceived.add_key(&anna, &record).is_err());
    assert!(!deceived.disproves_peer(&anna, b"junk"));
    assert!(deceived.add_key(&anna, b"junk").is_err());
}

#[test]
fn a_known_person_is_recognised_after_the_keys_change() {
    let boris = person("boris");
    let before = PeerIdentity::new(&boris.key_chain()).unwrap();
    let after = PeerIdentity::new(&boris.rotate().unwrap().key_chain()).unwrap();
    assert_eq!(after.username(), "boris");
    assert_eq!(after.version(), before.version() + 1);
    assert!(after.knows(&before.fingerprint()));
    assert!(!before.knows(&after.fingerprint()));
    assert!(PeerIdentity::new(b"junk").is_err());
}

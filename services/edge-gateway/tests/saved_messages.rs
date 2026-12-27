//! «Избранное» и личные данные, общие для устройств одного человека.

#![allow(clippy::expect_used, clippy::unwrap_used)]

mod common;

use common::{
    device::{PASSWORD, clock, to_peer},
    request, start_at,
};
use cryptox_e2ee::seal_private_data;
use cryptox_proto::{ClientWireOp, ClientWireRequestProto};

#[tokio::test]
async fn notes_to_oneself_survive_a_restart_and_stay_private() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("saved.redb");
    let srv = start_at(&db).await;
    for user in ["anna", "boris"] {
        srv.register(user).await;
    }
    let mut phone = srv.ws_as("anna").await;
    let mut boris = srv.ws_as("boris").await;
    for socket in [&mut phone, &mut boris] {
        let _ = socket.drain().await;
    }
    srv.send("anna", "anna", "купить хлеб").await;
    srv.send("anna", "boris", "привет").await;

    // Каждому устройству хозяина приходит одно событие, а не по одному за каждую сторону чата
    let (events, _, _) = phone.drain().await;
    let own = events
        .iter()
        .filter(|e| e.event_type == "new_message" && e.recipient == "anna");
    assert_eq!(own.count(), 1);
    let (events, _, _) = boris.drain().await;
    assert!(events.iter().all(|e| e.recipient != "anna"), "{events:?}");
    drop((phone, boris));
    srv.stop().await;

    let srv = start_at(&db).await;
    srv.login("anna", PASSWORD).await.unwrap();
    let notes = srv.history("anna", "anna").await;
    assert_eq!(notes.len(), 1);
    assert_eq!(notes[0].text, "купить хлеб");
    // Прочитать их, кроме хозяина, некому, и непрочитанными они не бывают
    assert!(notes[0].is_read_by_peer);
    let chats = srv
        .proto(request(ClientWireOp::SearchDirectory, "anna"))
        .await
        .peers;
    let saved = chats.iter().find(|chat| chat.username == "anna").unwrap();
    assert_eq!((chats.len(), saved.unread_count), (2, 0));

    // Поиск людей не выдает человеку его самого
    let mut search = request(ClientWireOp::SearchDirectory, "anna");
    search.search_query = "ann".to_string();
    assert!(srv.proto(search).await.peers.is_empty());

    assert!(srv.edit("anna", "anna", &notes[0].envelope, "молоко").await);
    assert_eq!(srv.history("anna", "anna").await[0].text, "молоко");
    assert!(srv.delete("anna", "anna", &notes[0].id, true).await);
    assert!(srv.history("anna", "anna").await.is_empty());
}

#[tokio::test]
async fn saved_messages_are_not_limited_like_letters_to_a_stranger() {
    let dir = tempfile::tempdir().unwrap();
    let srv = start_at(&dir.path().join("saved.redb")).await;
    srv.register("anna").await;
    let chat = srv.ready_chat("anna", "anna").await;
    for n in 0..150 {
        let note = chat.seal(&n.to_string(), Vec::new(), None, clock());
        let resp = srv.send_envelope("anna", "anna", note).await;
        assert!(resp.ok, "{n}: {}", resp.error_message);
    }
}

#[tokio::test]
async fn other_devices_learn_about_new_private_data() {
    let dir = tempfile::tempdir().unwrap();
    let srv = start_at(&dir.path().join("saved.redb")).await;
    for user in ["anna", "boris"] {
        srv.register(user).await;
    }
    srv.send("anna", "boris", "привет").await;
    let mut laptop = srv.ws_as("anna").await;
    let mut boris = srv.ws_as("boris").await;
    for socket in [&mut laptop, &mut boris] {
        let _ = socket.drain().await;
    }
    let keys = srv.keys_of("anna");
    let store = |data: &'static [u8]| {
        srv.proto(ClientWireRequestProto {
            private_data: Some(seal_private_data(&keys, 2, data).unwrap()),
            ..to_peer(ClientWireOp::StorePrivateData, "anna", "")
        })
    };
    assert!(store(b"phone").await.ok);
    // Опоздавшая запись ничего не изменила, сообщать не о чем
    assert!(store(b"tablet").await.ok);

    let (events, _, _) = laptop.drain().await;
    let changes: Vec<u32> = events
        .iter()
        .filter(|e| e.event_type == "private_data_changed")
        .map(|e| e.wire_bytes_len)
        .collect();
    assert_eq!(changes, [2]);
    let (events, _, _) = boris.drain().await;
    assert!(events.is_empty(), "{events:?}");
}

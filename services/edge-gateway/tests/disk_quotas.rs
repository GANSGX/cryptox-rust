//! Ни один человек и ни поток новых аккаунтов не займет весь диск.

#![allow(clippy::expect_used, clippy::unwrap_used)]

mod common;

use common::{
    device::{PASSWORD, clock, to_peer},
    request, start_with,
};
use cryptox_e2ee::create_chat_key;
use cryptox_proto::{ClientWireOp, ClientWireRequestProto};
use edge_gateway::hex::to_hex;

#[tokio::test]
async fn messages_have_their_own_limit_and_deleting_returns_the_space() {
    let srv = start_with(|options| options.user_messages_bytes = 60_000).await;
    srv.register("anna").await;
    srv.register("boris").await;
    let chat = srv.ready_chat("anna", "boris").await;
    let long = "x".repeat(20_000);
    let mut sent = Vec::new();
    let refused = loop {
        let envelope = chat.seal(&long, Vec::new(), None, clock());
        let resp = srv.send_envelope("anna", "boris", envelope.clone()).await;
        if !resp.ok {
            break resp.error_message;
        }
        sent.push(envelope);
        assert!(sent.len() < 10, "место под сообщения не ограничено");
    };
    assert!(refused.contains("Место для сообщений"), "{refused}");
    assert!(sent.len() >= 2);
    // Правкой предел тоже не обойти, а собеседнику он не мешает
    assert!(!srv.edit("anna", "boris", &sent[0], &long).await);
    srv.send("boris", "anna", "у меня место есть").await;

    // Сообщение удалил собеседник, место вернулось автору
    let id = to_hex(&sent[0].message_id);
    assert!(srv.delete("boris", "anna", &id, true).await);
    srv.send("anna", "boris", "снова пишу").await;
    // Короткая правка освобождает место длинного сообщения
    assert!(srv.edit("anna", "boris", &sent[1], "коротко").await);
    let used = |name| {
        let account = srv.state.account(name).unwrap();
        let storage = &srv.state.storage;
        storage.message_bytes(srv.state.tenant_id, account.user_id)
    };
    assert!(used("anna").unwrap() < 30_000);
}

/// Диск заполнен, файл базы не уменьшается, но удаленное место внутри него снова доступно.
#[tokio::test]
async fn deleting_files_lets_people_write_again_on_a_full_disk() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("a.redb");
    let srv = common::start_at(&db).await;
    srv.register("anna").await;
    srv.register("boris").await;
    let chat = srv.ready_chat("anna", "boris").await;
    let media_id = [3; 16];
    for index in 0..160 {
        let resp = srv
            .proto(ClientWireRequestProto {
                media_id: to_hex(&media_id),
                chunk_index: index,
                chunk_data: vec![7; 128 * 1024],
                ..request(ClientWireOp::UploadMediaChunk, "anna")
            })
            .await;
        assert!(resp.ok, "{}", resp.error_message);
    }
    let file = chat.seal("файл", vec![media_id.to_vec()], None, clock());
    assert!(srv.send_envelope("anna", "boris", file.clone()).await.ok);
    srv.stop().await;

    let srv = start_with(|options| {
        options.storage.path.clone_from(&db);
        options.min_free_bytes = u64::MAX;
    })
    .await;
    srv.login("anna", PASSWORD).await.unwrap();
    let write = async || {
        let chat = srv.chat("anna", "boris").await;
        let envelope = chat.seal("еще", Vec::new(), None, clock());
        srv.send_envelope("anna", "boris", envelope).await.ok
    };
    assert!(!write().await);
    let before = std::fs::metadata(&db).unwrap().len();
    let id = to_hex(&file.message_id);
    assert!(srv.delete("anna", "boris", &id, true).await);
    assert!(write().await);
    assert!(std::fs::metadata(&db).unwrap().len() <= before);
}

#[tokio::test]
async fn chat_keys_use_the_space_of_their_creator() {
    let srv = start_with(|options| options.user_messages_bytes = 5_000).await;
    for name in ["anna", "boris", "vera", "gleb"] {
        srv.register(name).await;
    }
    let anna = srv.keys_of("anna");
    let publish = async |peer: &str| {
        let keys = srv.keys_of(peer);
        let (record, _) = create_chat_key(&anna, keys.public(), 1, clock()).unwrap();
        srv.proto(ClientWireRequestProto {
            chat_key: Some(record),
            ..to_peer(ClientWireOp::PublishChatKey, "anna", peer)
        })
        .await
        .ok
    };
    // Ключ занимает около 2,7 КБ, и третий уже не помещается
    assert!(publish("boris").await);
    assert!(publish("vera").await);
    assert!(!publish("gleb").await);
}

#[tokio::test]
async fn a_nearly_full_disk_stops_growth_but_not_reading_and_deleting() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("a.redb");
    let srv = common::start_at(&db).await;
    srv.register("anna").await;
    srv.register("boris").await;
    srv.send("anna", "boris", "привет").await;
    srv.stop().await;

    let srv = start_with(|options| {
        options.storage.path.clone_from(&db);
        options.min_free_bytes = u64::MAX;
    })
    .await;
    srv.login("anna", PASSWORD).await.unwrap();
    let history = srv.history("anna", "boris").await;
    assert_eq!(history.len(), 1);
    let chat = srv.chat("anna", "boris").await;
    let envelope = chat.seal("еще", Vec::new(), None, clock());
    let resp = srv.send_envelope("anna", "boris", envelope).await;
    assert!(resp.error_message.contains("заканчивается место"));
    assert!(srv.try_register("vera", "vera@mail.ru").await.is_err());
    let upload = srv
        .proto(ClientWireRequestProto {
            media_id: to_hex(&[1; 16]),
            chunk_data: vec![7; 100],
            ..request(ClientWireOp::UploadMediaChunk, "anna")
        })
        .await;
    assert!(!upload.ok);
    assert!(srv.delete("anna", "boris", &history[0].id, true).await);
    let read = to_peer(ClientWireOp::FetchChatHistory, "anna", "boris");
    assert!(srv.proto(read).await.messages.is_empty());
}

#[tokio::test]
async fn one_address_cannot_create_endless_accounts() {
    let srv = start_with(|options| options.registrations_per_hour = 3).await;
    for name in ["anna", "boris", "vera"] {
        srv.register(name).await;
    }
    let refused = srv.try_register("gleb", "gleb@mail.ru").await.unwrap_err();
    assert!(refused.contains("Слишком много"), "{refused}");
    srv.login("anna", PASSWORD).await.unwrap();
}

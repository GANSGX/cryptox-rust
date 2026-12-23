//! Изоляция событий WebSocket и защита загруженных медиа от чужих пользователей.

#![allow(clippy::expect_used, clippy::unwrap_used)]

mod common;

use common::{TestServer, request, start};
use cryptox_proto::{ClientWireOp, ClientWireRequestProto, ClientWireResponseProto};

#[tokio::test]
async fn sockets_receive_only_their_own_conversations() {
    let srv = start(None, false).await;
    for user in ["anna", "boris", "mallory"] {
        srv.register(user).await;
    }
    let mut anna = srv.ws_as("anna").await;
    let mut boris = srv.ws_as("boris").await;
    let mut mallory = srv.ws_as("mallory").await;
    for socket in [&mut anna, &mut boris, &mut mallory] {
        let _ = socket.drain().await;
    }

    assert!(srv.send("anna", "boris", "секрет").await.ok);
    // Сервер обязан подставить настоящего отправителя вместо «anna»
    mallory.send_event("typing", "anna", "boris").await;
    anna.send_event("recording_voice", "anna", "boris").await;

    let (events, texts, _) = boris.drain().await;
    let mut seen: Vec<(&str, &str)> = events
        .iter()
        .map(|e| (e.event_type.as_str(), e.sender.as_str()))
        .collect();
    seen.sort_unstable();
    assert_eq!(
        seen,
        [
            ("new_message", "anna"),
            ("recording_voice", "anna"),
            ("typing", "mallory"),
        ]
    );
    assert!(texts.is_empty(), "{texts:?}");

    let (events, texts, closed) = mallory.drain().await;
    assert!(!closed);
    assert!(texts.is_empty(), "{texts:?}");
    assert!(events.iter().all(|e| e.sender == "mallory"), "{events:?}");
}

#[tokio::test]
async fn typing_flood_from_one_socket_is_limited() {
    let srv = start(None, false).await;
    srv.register("anna").await;
    srv.register("mallory").await;
    let mut anna = srv.ws_as("anna").await;
    let mut mallory = srv.ws_as("mallory").await;
    let _ = anna.drain().await;
    for _ in 0..500 {
        mallory.send_event("typing", "mallory", "anna").await;
    }
    let (events, _, _) = anna.drain().await;
    let typing = events.iter().filter(|e| e.event_type == "typing").count();
    assert!((1..=100).contains(&typing), "дошло {typing} событий");
}

async fn upload(srv: &TestServer, user: &str, peer: &str, id: &str, data: &[u8]) -> bool {
    srv.proto(ClientWireRequestProto {
        peer_username: peer.to_string(),
        attachment_media_id: id.to_string(),
        voice_chunk_data: data.to_vec(),
        ..request(ClientWireOp::UploadVoiceChunk, user)
    })
    .await
    .ok
}

async fn media_op(
    srv: &TestServer,
    op: ClientWireOp,
    user: &str,
    peer: &str,
    id: &str,
) -> ClientWireResponseProto {
    srv.proto(ClientWireRequestProto {
        peer_username: peer.to_string(),
        attachment_media_id: id.to_string(),
        ..request(op, user)
    })
    .await
}

async fn send_file(srv: &TestServer, from: &str, to: &str, id: &str) -> ClientWireResponseProto {
    srv.proto(ClientWireRequestProto {
        peer_username: to.to_string(),
        attachment_media_id: id.to_string(),
        attachment_file_name: "a.txt".to_string(),
        attachment_mime_type: "text/plain".to_string(),
        attachment_total_bytes: 5,
        attachment_total_chunks: 1,
        ..request(ClientWireOp::SendChatMessage, from)
    })
    .await
}

#[tokio::test]
async fn media_cannot_be_overwritten_or_deleted_by_others() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("media.redb");
    let sent = "0190000000007000800000000000aa01";
    let cancelled = "0190000000007000800000000000aa02";

    let srv = start(Some(&db), false).await;
    for user in ["anna", "boris", "mallory"] {
        srv.register(user).await;
    }
    let discard = ClientWireOp::DiscardVoiceUpload;
    let fetch = ClientWireOp::FetchVoiceChunks;

    // Во время загрузки
    assert!(upload(&srv, "anna", "boris", sent, b"hello").await);
    assert!(!upload(&srv, "mallory", "boris", sent, b"evil!").await);
    assert!(!media_op(&srv, discard, "mallory", "boris", sent).await.ok);
    assert!(!send_file(&srv, "mallory", "boris", sent).await.ok);

    // После отправки медиа неизменяемо для всех
    let reply = send_file(&srv, "anna", "boris", sent).await;
    assert!(reply.ok, "{}", reply.error_message);
    assert!(!upload(&srv, "mallory", "boris", sent, b"evil!").await);
    assert!(!media_op(&srv, discard, "boris", "anna", sent).await.ok);
    assert!(!send_file(&srv, "boris", "anna", sent).await.ok);

    // Собственную неотправленную загрузку отменить можно
    assert!(upload(&srv, "anna", "boris", cancelled, b"draft").await);
    assert!(media_op(&srv, discard, "anna", "boris", cancelled).await.ok);
    let gone = media_op(&srv, fetch, "anna", "boris", cancelled).await;
    assert!(gone.voice_chunks.is_empty());
    srv.stop().await;

    // Защита держится и после перезапуска, получатель читает исходный файл
    let srv = start(Some(&db), false).await;
    for user in ["boris", "mallory"] {
        assert!(srv.login(user, common::PASSWORD).await.ok);
    }
    assert!(!upload(&srv, "mallory", "boris", sent, b"evil!").await);
    let file = media_op(&srv, fetch, "boris", "anna", sent).await;
    assert_eq!(file.voice_chunks, [b"hello".to_vec()]);
}

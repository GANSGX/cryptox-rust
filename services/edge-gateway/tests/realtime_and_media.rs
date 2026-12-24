//! Изоляция событий WebSocket и защита загруженных файлов от чужих пользователей.

#![allow(clippy::expect_used, clippy::unwrap_used)]

mod common;

use common::{
    TestServer,
    device::{PASSWORD, clock, to_peer},
    start, start_at,
};
use cryptox_e2ee::open_media_chunk;
use cryptox_proto::{ClientWireOp, ClientWireRequestProto, ClientWireResponseProto};
use edge_gateway::hex::to_hex;

#[tokio::test]
async fn sockets_receive_only_their_own_conversations() {
    let srv = start().await;
    for user in ["anna", "boris", "mallory"] {
        srv.register(user).await;
    }
    let mut anna = srv.ws_as("anna").await;
    let mut boris = srv.ws_as("boris").await;
    let mut mallory = srv.ws_as("mallory").await;
    for socket in [&mut anna, &mut boris, &mut mallory] {
        let _ = socket.drain().await;
    }

    srv.send("anna", "boris", "секрет").await;
    // Незнакомец не виден, а чужое имя в событии сервер заменяет настоящим
    mallory.send_event("typing", "anna", "boris").await;
    anna.send_event("recording_voice", "mallory", "boris").await;

    let (events, texts, _) = boris.drain().await;
    let mut seen: Vec<(&str, &str)> = events
        .iter()
        .map(|e| (e.event_type.as_str(), e.sender.as_str()))
        .collect();
    seen.sort_unstable();
    assert_eq!(
        seen,
        [("new_message", "anna"), ("recording_voice", "anna"),]
    );
    assert!(texts.is_empty(), "{texts:?}");

    let (events, texts, closed) = mallory.drain().await;
    assert!(!closed);
    assert!(texts.is_empty(), "{texts:?}");
    assert!(events.iter().all(|e| e.sender == "mallory"), "{events:?}");
}

/// Сколько «печатает» дошло до Анны от Мэллори со всех ее соединений и цела ли связь Анны.
async fn typing_flood(srv: &TestServer) -> (usize, bool) {
    let mut anna = srv.ws_as("anna").await;
    let mut sockets = Vec::new();
    for _ in 0..32 {
        sockets.push(srv.ws_as("mallory").await);
    }
    let _ = anna.drain().await;
    for _ in 0..20 {
        for socket in &mut sockets {
            socket.send_event("typing", "mallory", "anna").await;
        }
    }
    let (events, _, closed) = anna.drain().await;
    let typing = events.iter().filter(|e| e.event_type == "typing");
    (typing.count(), closed)
}

#[tokio::test(flavor = "multi_thread")]
async fn typing_flood_reaches_nobody_and_never_breaks_a_connection() {
    let srv = start().await;
    srv.register("anna").await;
    srv.register("mallory").await;
    assert_eq!(typing_flood(&srv).await, (0, false), "незнакомец");

    srv.send("mallory", "anna", "привет").await;
    tokio::time::sleep(std::time::Duration::from_secs(1)).await;
    let (typing, closed) = typing_flood(&srv).await;
    assert!((1..=60).contains(&typing) && !closed, "{typing} {closed}");
}

async fn discard(srv: &TestServer, user: &str, id: [u8; 16]) -> bool {
    srv.proto(ClientWireRequestProto {
        media_id: to_hex(&id),
        ..to_peer(ClientWireOp::DiscardMediaUpload, user, "")
    })
    .await
    .ok
}

async fn fetch(
    srv: &TestServer,
    user: &str,
    peer: &str,
    message: &str,
    id: [u8; 16],
) -> ClientWireResponseProto {
    srv.proto(ClientWireRequestProto {
        media_id: to_hex(&id),
        target_message_id: message.to_string(),
        ..to_peer(ClientWireOp::FetchMediaChunks, user, peer)
    })
    .await
}

async fn send_file(srv: &TestServer, from: &str, to: &str, id: [u8; 16]) -> bool {
    let chat = srv.ready_chat(from, to).await;
    let envelope = chat.seal("файл", vec![id.to_vec()], None, clock());
    let sent = srv.send_envelope(from, to, envelope.clone()).await.ok;
    if sent {
        // Повтор после обрыва связи тоже успешен
        assert!(srv.send_envelope(from, to, envelope).await.ok);
    }
    sent
}

#[tokio::test]
async fn files_are_readable_only_in_their_chat_and_cannot_be_changed() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("media.redb");
    let (sent, cancelled) = ([0xA1; 16], [0xA2; 16]);
    let srv = start_at(&db).await;
    for user in ["anna", "boris", "mallory"] {
        srv.register(user).await;
    }

    // Во время загрузки
    let key = srv.upload("anna", sent, b"hello").await.unwrap();
    assert!(srv.upload("mallory", sent, b"evil!").await.is_none());
    assert!(!discard(&srv, "mallory", sent).await);
    assert!(!send_file(&srv, "mallory", "boris", sent).await);

    // После отправки файл неизменяем для всех
    assert!(send_file(&srv, "anna", "boris", sent).await);
    let message = srv.history("boris", "anna").await.remove(0).id;
    for user in ["anna", "boris", "mallory"] {
        assert!(srv.upload(user, sent, b"evil!").await.is_none(), "{user}");
        assert!(!discard(&srv, user, sent).await, "{user}");
    }
    assert!(!send_file(&srv, "boris", "anna", sent).await);
    assert!(!send_file(&srv, "anna", "mallory", sent).await);

    // Собственную неотправленную загрузку отменить можно
    assert!(srv.upload("anna", cancelled, b"draft").await.is_some());
    assert!(discard(&srv, "anna", cancelled).await);
    srv.stop().await;

    // Защита держится и после перезапуска
    let srv = start_at(&db).await;
    for user in ["anna", "boris", "mallory"] {
        srv.login(user, PASSWORD).await.unwrap();
    }
    assert!(srv.upload("mallory", sent, b"evil!").await.is_none());
    assert!(!fetch(&srv, "mallory", "boris", &message, sent).await.ok);
    assert!(!fetch(&srv, "boris", "anna", &message, cancelled).await.ok);
    let file = fetch(&srv, "boris", "anna", &message, sent).await;
    assert_eq!(file.media_chunks.len(), 1);
    assert_ne!(file.media_chunks[0], b"hello");
    let open = open_media_chunk(&key, &sent, 0, &file.media_chunks[0]);
    assert_eq!(open.unwrap(), b"hello");

    // Вместе с сообщением файл исчезает и с диска
    assert!(srv.delete("anna", "boris", &message, true).await);
    let left = srv
        .state
        .storage
        .fetch_media_chunks(srv.state.tenant_id, sent, 0, 1)
        .unwrap();
    assert!(left.0.is_empty());
}

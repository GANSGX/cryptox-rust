//! Место под файлы, брошенные загрузки, личные списки и журнал ключей для контролёров.

#![allow(clippy::expect_used, clippy::unwrap_used)]

mod common;

use common::{
    STORAGE_KEY, TestServer,
    device::{PASSWORD, clock},
    request, start_at, start_with,
};
use cryptox_keylog::AuditedLog;
use cryptox_proto::{ClientWireOp, ClientWireRequestProto, KeyLogAuditProto, UserId};
use cryptox_storage::{EncryptedStorageEngine, NewChunk};
use edge_gateway::hex::to_hex;
use std::time::Duration;

async fn put(srv: &TestServer, user: &str, id: [u8; 16], index: u32, len: usize) -> String {
    let resp = srv
        .proto(ClientWireRequestProto {
            media_id: to_hex(&id),
            chunk_index: index,
            chunk_data: vec![7; len],
            ..request(ClientWireOp::UploadMediaChunk, user)
        })
        .await;
    resp.error_message
}

async fn listed(srv: &TestServer, user: &str) -> Vec<String> {
    let resp = srv
        .proto(request(ClientWireOp::SearchDirectory, user))
        .await;
    resp.peers.into_iter().map(|p| p.username).collect()
}

#[tokio::test]
async fn one_user_cannot_fill_the_disk() {
    let srv = start_with(|options| options.user_storage_bytes = 300_000).await;
    srv.register("anna").await;
    srv.register("boris").await;
    let (first, second) = ([1; 16], [2; 16]);
    assert_eq!(put(&srv, "anna", first, 0, 130_000).await, "");
    assert_eq!(put(&srv, "anna", first, 1, 130_000).await, "");
    let refused = put(&srv, "anna", second, 0, 130_000).await;
    assert!(refused.contains("Место для файлов"), "{refused}");
    assert_eq!(
        put(&srv, "boris", second, 0, 130_000).await,
        "",
        "квота личная"
    );
    let too_long = put(&srv, "boris", second, 1_639, 10).await;
    assert!(too_long.contains("слишком большой"), "{too_long}");

    // Удаление сообщения с файлом возвращает место
    let chat = srv.ready_chat("anna", "boris").await;
    let envelope = chat.seal("файл", vec![first.to_vec()], None, clock());
    let id = to_hex(&envelope.message_id);
    assert!(srv.send_envelope("anna", "boris", envelope).await.ok);
    assert!(!put(&srv, "anna", [3; 16], 0, 130_000).await.is_empty());
    assert!(srv.delete("anna", "boris", &id, true).await);
    assert_eq!(put(&srv, "anna", [3; 16], 0, 130_000).await, "");
}

#[tokio::test]
async fn abandoned_uploads_disappear_and_personal_lists_survive_a_restart() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("limits.redb");
    let srv = start_at(&db).await;
    srv.register("anna").await;
    srv.register("boris").await;
    srv.send("anna", "boris", "раз").await;
    srv.send("anna", "boris", "два").await;
    let first = srv.history("boris", "anna").await.remove(0).id;
    assert!(srv.delete("boris", "anna", &first, false).await);
    let fresh = [4; 16];
    assert_eq!(put(&srv, "anna", fresh, 0, 1_000).await, "");
    let owner = UserId::from_slice(&srv.keys_of("anna").public().user_id).unwrap();
    let tenant = srv.state.tenant_id;
    srv.stop().await;

    // Загрузка, которую начали двое суток назад, а сервер с тех пор перезапускали
    let old = [5; 16];
    {
        let storage = EncryptedStorageEngine::open_or_create(&db, &STORAGE_KEY, 64).unwrap();
        let chunk = NewChunk {
            media_id: old,
            index: 0,
            data: b"old",
            owner,
            now_ms: clock() - 48 * 3_600_000,
            max_media_bytes: 1_000,
        };
        storage.put_media_chunk(tenant, &chunk).unwrap();
    }

    let srv = start_at(&db).await;
    let exists = |id| srv.state.storage.get_media(tenant, id).unwrap().is_some();
    for _ in 0..100 {
        if !exists(old) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert!(!exists(old), "брошенная загрузка осталась на диске");
    assert!(exists(fresh), "свежую загрузку еще могут закончить");

    for user in ["anna", "boris"] {
        srv.login(user, PASSWORD).await.unwrap();
    }
    assert_eq!(listed(&srv, "anna").await, ["boris"]);
    assert_eq!(listed(&srv, "boris").await, ["anna"]);
    assert_eq!(srv.history("boris", "anna").await.len(), 1);
    assert_eq!(srv.history("anna", "boris").await.len(), 2);
}

#[tokio::test]
async fn anyone_can_audit_the_key_log_but_not_flood_it() {
    let srv = start_with(|_| {}).await;
    for user in ["anna", "boris", "vera"] {
        srv.register(user).await;
    }
    let audit = srv
        .raw("GET", "/key-log/audit/0", "", "text/plain", b"")
        .await;
    assert_eq!(audit.status(), 200);
    assert!(!audit.text().contains("anna"));
    let audit = KeyLogAuditProto::from_wire_bytes(&audit.body).unwrap();
    let mut log = AuditedLog::default();
    log.extend(&audit).unwrap();
    log.matches(audit.head.as_ref().unwrap()).unwrap();
    assert_eq!(log.size(), 4);

    let bad = srv
        .raw("GET", "/key-log/audit/x", "", "text/plain", b"")
        .await;
    assert_eq!(bad.status(), 400);
    let mut last = 200;
    for _ in 0..310 {
        let reply = srv
            .raw("GET", "/key-log/audit/3", "", "text/plain", b"")
            .await;
        last = reply.status();
        if last != 200 {
            assert!(reply.head.contains("retry-after: 10"), "{}", reply.head);
            break;
        }
    }
    assert_eq!(last, 429);
}

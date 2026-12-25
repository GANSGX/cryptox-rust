//! Поврежденная база: сервер честно сообщает о сбое, не падает и не отдает испорченное.

#![allow(clippy::expect_used, clippy::unwrap_used)]

mod common;

use common::{
    TestServer,
    device::{PASSWORD, clock, to_peer},
    options, request, services, start_at,
};
use cryptox_proto::{ClientWireOp, ClientWireRequestProto};
use edge_gateway::state::GatewayState;
use redb::{Database, ReadableTable, TableDefinition};
use std::path::Path;

/// Портит последний байт каждой записи таблицы: так выглядит сбой диска или чужая правка.
fn damage<const KEY: usize>(db: &Path, table: &str) {
    let definition: TableDefinition<'_, [u8; KEY], &[u8]> = TableDefinition::new(table);
    let db = Database::open(db).unwrap();
    let txn = db.begin_write().unwrap();
    {
        let mut table = txn.open_table(definition).unwrap();
        let rows: Vec<_> = table
            .iter()
            .unwrap()
            .map(|row| row.unwrap())
            .map(|(key, value)| (key.value(), value.value().to_vec()))
            .collect();
        assert!(!rows.is_empty(), "портить нечего");
        for (key, mut value) in rows {
            *value.last_mut().unwrap() ^= 1;
            table.insert(key, value.as_slice()).unwrap();
        }
    }
    txn.commit().unwrap();
}

async fn fails(srv: &TestServer, req: ClientWireRequestProto, op: &str) {
    let reply = srv.proto(req).await;
    assert!(!reply.ok, "{op} отдает испорченное");
    let text = &reply.error_message;
    assert!(text.contains("еще раз"), "{op}: {text}");
    let metrics = srv.admin("GET", "/metrics", "").await.text();
    let line = format!(r#"cryptox_operations_total{{op="{op}",outcome="failed"}} 1"#);
    assert!(metrics.contains(&line), "{op} не посчитан сбоем");
}

#[tokio::test]
async fn damaged_records_are_a_visible_failure_and_the_rest_keeps_working() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("test.redb");
    let srv = start_at(&db).await;
    srv.register("anna").await;
    srv.register("boris").await;
    srv.send("anna", "boris", "привет").await;
    let cookie = srv.cookie_of("anna");
    srv.stop().await;

    damage::<48>(&db, "messages_timeline_v2");
    damage::<32>(&db, "private_data_v1");
    damage::<36>(&db, "chat_keys_v1");
    let srv = start_at(&db).await;
    srv.keep_cookie("anna", &cookie);

    let history = to_peer(ClientWireOp::FetchChatHistory, "anna", "boris");
    fails(&srv, history, "history_fetch").await;
    let private = request(ClientWireOp::FetchPrivateData, "anna");
    fails(&srv, private, "private_data_fetch").await;
    let keys = to_peer(ClientWireOp::FetchChatKeys, "anna", "boris");
    fails(&srv, keys, "chat_keys_fetch").await;
    // Аккаунты целы, поэтому новые люди и состояние работают
    srv.register("vera").await;
    assert!(srv.proto(request(ClientWireOp::GetState, "anna")).await.ok);
}

#[tokio::test]
async fn nothing_is_written_or_deleted_over_damaged_messages() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("test.redb");
    let srv = start_at(&db).await;
    srv.register("anna").await;
    srv.register("boris").await;
    srv.send("anna", "boris", "привет").await;
    let id = srv.history("anna", "boris").await.remove(0).id;
    srv.stop().await;

    damage::<48>(&db, "messages_timeline_v2");
    damage::<32>(&db, "message_bytes_v1");
    let srv = start_at(&db).await;
    srv.login("anna", PASSWORD).await.unwrap();
    let chat = srv.chat("anna", "boris").await;
    let message = ClientWireRequestProto {
        envelope: Some(chat.seal("ещё одно", Vec::new(), None, clock())),
        ..to_peer(ClientWireOp::SendChatMessage, "anna", "boris")
    };
    fails(&srv, message, "message_send").await;
    let removal = ClientWireRequestProto {
        target_message_id: id,
        delete_for_everyone: true,
        ..to_peer(ClientWireOp::DeleteChatMessage, "anna", "boris")
    };
    fails(&srv, removal, "message_delete").await;
}

/// Сервер, поднявшийся без части данных, выглядел бы исправным, а люди потеряли бы аккаунты.
#[tokio::test]
async fn a_server_never_starts_without_a_part_of_its_data() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("test.redb");
    let srv = start_at(&db).await;
    srv.register("anna").await;
    srv.register("boris").await;
    srv.send("anna", "boris", "привет").await;
    srv.upload("anna", [7; 16], b"photo").await.unwrap();
    srv.stop().await;

    let start = |path: &Path| GatewayState::new(services::new_gateway(), options(path));
    type Damage = fn(&Path);
    let cases: [(&str, Damage); 5] = [
        ("аккаунты", |db| damage::<48>(db, "accounts_v2")),
        ("списки чатов", |db| damage::<48>(db, "chats_v1")),
        ("сессии", |db| damage::<32>(db, "sessions_v2")),
        ("список файлов", |db| {
            damage::<32>(db, "media_v1")
        }),
        ("", |db| damage::<32>(db, "server_secrets_v1")),
    ];
    for (reason, spoil) in cases {
        let copy = dir.path().join("damaged.redb");
        std::fs::copy(&db, &copy).unwrap();
        spoil(&copy);
        let refusal = start(&copy)
            .err()
            .expect("сервер поднялся без части данных");
        assert!(refusal.contains(reason), "{reason}: {refusal}");
    }
    assert!(start(&db).is_ok(), "целая база открывается");
}

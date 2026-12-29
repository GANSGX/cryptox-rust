//! Уведомления о входах: хозяин узнает о чужом входе, а вор не может спрятать или подтвердить его.

#![allow(clippy::expect_used, clippy::unwrap_used)]

mod common;

use common::{STORAGE_KEY, TestServer, device::PASSWORD, request, start, start_at};
use cryptox_proto::{
    ClientWireOp, ClientWireRequestProto, ClientWireResponseProto, LoginNoticeProto, LoginState,
};
use cryptox_storage::EncryptedStorageEngine;
use edge_gateway::state::tenant_id;
use prost::Message;
use std::path::Path;

const DAY_MS: u64 = 24 * 60 * 60 * 1000;
const FIREFOX: &str =
    "User-Agent: Mozilla/5.0 (X11; Linux x86_64; rv:142.0) Gecko/20100101 Firefox/142.0\r\n";

/// Входит еще раз и возвращает cookie нового устройства.
async fn enter(srv: &TestServer, headers: &str) -> String {
    srv.login_reply("anna", headers).await.cookie().unwrap()
}

async fn call(
    srv: &TestServer,
    cookie: &str,
    op: ClientWireOp,
    device_id: &[u8],
) -> ClientWireResponseProto {
    let req = ClientWireRequestProto {
        device_id: device_id.to_vec(),
        ..request(op, "anna")
    };
    let reply = srv.proto_with(&format!("Cookie: {cookie}\r\n"), &req).await;
    ClientWireResponseProto::decode(reply.body.as_slice()).unwrap()
}

async fn notices(srv: &TestServer, cookie: &str) -> Vec<LoginNoticeProto> {
    let resp = call(srv, cookie, ClientWireOp::FetchLoginNotices, &[]).await;
    assert!(resp.ok, "{}", resp.error_message);
    resp.login_notices
}

async fn confirm(srv: &TestServer, cookie: &str, id: &[u8]) -> bool {
    call(srv, cookie, ClientWireOp::ConfirmLogin, id).await.ok
}

/// Все открытые входы становятся на сутки старше.
fn wait_a_day(db: &Path) {
    let tenant = tenant_id().unwrap();
    let engine = EncryptedStorageEngine::open_or_create(db, &STORAGE_KEY, 10).unwrap();
    let mut sessions = engine.load_all_sessions(tenant).unwrap();
    for (_, session) in &mut sessions {
        session.created_ms -= DAY_MS;
    }
    engine.put_sessions(tenant, &sessions).unwrap();
}

#[tokio::test]
async fn the_owner_learns_about_a_login_and_ends_it() {
    let srv = start().await;
    srv.register("anna").await;
    let owner = srv.cookie_of("anna");
    assert!(notices(&srv, &owner).await.is_empty());
    let mut socket = srv.ws_as("anna").await;
    let _ = socket.drain().await;

    let thief = enter(&srv, FIREFOX).await;
    let (events, ..) = socket.drain().await;
    assert!(events.iter().any(|e| e.event_type == "devices_changed"));
    let seen = notices(&srv, &owner).await;
    assert_eq!(seen.len(), 1);
    assert_eq!(seen[0].name, "Firefox 142, Linux");
    assert!(seen[0].is_local && seen[0].created_ms > 0);
    assert_eq!(seen[0].state(), LoginState::Open);
    assert!(seen[0].can_end && seen[0].can_confirm && !seen[0].is_own);

    let ended = call(&srv, &owner, ClientWireOp::EndDevice, &seen[0].id).await;
    assert!(ended.ok);
    let after = call(&srv, &thief, ClientWireOp::FetchLoginNotices, &[]).await;
    assert!(!after.ok && after.login_notices.is_empty());
    let seen = notices(&srv, &owner).await;
    assert_eq!(seen[0].state(), LoginState::Ended);
    assert!(!seen[0].can_end && !seen[0].can_confirm);
    // Завершенный вход уже не подтвердить
    assert!(confirm(&srv, &owner, &seen[0].id).await);
    assert_eq!(notices(&srv, &owner).await[0].state(), LoginState::Ended);
}

#[tokio::test]
async fn a_thief_can_neither_confirm_nor_hide_the_login() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("notices.redb");
    let srv = start_at(&db).await;
    srv.register("anna").await;
    let owner = srv.cookie_of("anna");
    let thief = enter(&srv, "").await;
    let second = enter(&srv, "").await;

    let seen = notices(&srv, &thief).await;
    assert!(seen[0].is_own && !seen[0].can_end && !seen[0].can_confirm);
    // Второй свой вход вор завершить может, а выдать его за вход хозяина нет
    assert!(seen[1].can_end && !seen[1].can_confirm);
    for (cookie, id) in [
        (&thief, &seen[0].id),
        (&thief, &seen[1].id),
        (&second, &seen[0].id),
    ] {
        let refused = call(&srv, cookie, ClientWireOp::ConfirmLogin, id).await;
        assert!(!refused.ok && refused.error_message.contains("вошли раньше"));
    }
    let states = |list: &[LoginNoticeProto]| list.iter().map(|n| n.state()).collect::<Vec<_>>();
    let open = LoginState::Open;
    assert_eq!(states(&notices(&srv, &owner).await), [open, open]);

    // Вор выходит сам и входит много раз: первое уведомление остается
    let logout = format!("Cookie: {thief}\r\n");
    let left = srv
        .raw("POST", "/api/auth/logout", &logout, "text/plain", b"")
        .await;
    assert!(left.status() < 300, "{}", left.status());
    let after = notices(&srv, &owner).await;
    assert_eq!(states(&after), [LoginState::Left, open]);
    srv.stop().await;

    let srv = start_at(&db).await;
    assert_eq!(notices(&srv, &owner).await[0].id, seen[0].id);
}

#[tokio::test]
async fn a_confirmed_device_is_trusted_and_a_stranger_becomes_so_in_a_day() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("trusted.redb");
    let srv = start_at(&db).await;
    srv.register("anna").await;
    let owner = srv.cookie_of("anna");
    let laptop = enter(&srv, "").await;
    let phone = enter(&srv, "").await;
    let ids: Vec<_> = notices(&srv, &owner)
        .await
        .into_iter()
        .map(|n| n.id)
        .collect();

    assert!(!confirm(&srv, &laptop, &ids[1]).await);
    assert!(confirm(&srv, &owner, &ids[0]).await);
    assert_eq!(
        notices(&srv, &laptop).await[0].state(),
        LoginState::Confirmed
    );
    assert!(confirm(&srv, &laptop, &ids[1]).await);

    let tablet = enter(&srv, "").await;
    let last = enter(&srv, "").await;
    let ids: Vec<_> = notices(&srv, &owner)
        .await
        .into_iter()
        .map(|n| n.id)
        .collect();
    assert!(!confirm(&srv, &tablet, &ids[3]).await);
    srv.stop().await;
    wait_a_day(&db);
    let srv = start_at(&db).await;
    assert!(confirm(&srv, &tablet, &ids[3]).await);
    assert!(notices(&srv, &last).await[3].is_own);
    assert_eq!(notices(&srv, &phone).await.len(), 4);
}

#[tokio::test]
async fn a_password_reset_is_announced_and_other_people_see_nothing() {
    let srv = start().await;
    let recovery_key = srv.register("anna").await;
    srv.register("boris").await;
    srv.recover("anna", &recovery_key, "OtherPass#806")
        .await
        .unwrap();
    assert!(srv.login("anna", PASSWORD).await.is_err());
    let own = notices(&srv, &srv.cookie_of("anna")).await;
    assert_eq!(own.len(), 1);
    assert!(own[0].is_own);

    let foreign = srv
        .proto(request(ClientWireOp::FetchLoginNotices, "boris"))
        .await;
    assert!(foreign.ok && foreign.login_notices.is_empty());
}

//! Попытки действовать без входа, от чужого имени и с чужого сайта. Каждая обязана быть отклонена.

#![allow(clippy::expect_used, clippy::unwrap_used)]

mod common;

use common::{
    device::{PASSWORD, to_peer},
    request, start, start_at, start_with,
};
use cryptox_proto::{ClientWireOp, SignedSessionToken};

const PRIVATE_OPS: [ClientWireOp; 22] = [
    ClientWireOp::GetState,
    ClientWireOp::SearchDirectory,
    ClientWireOp::FetchChatKeys,
    ClientWireOp::PublishChatKey,
    ClientWireOp::SendChatMessage,
    ClientWireOp::FetchChatHistory,
    ClientWireOp::MarkChatRead,
    ClientWireOp::EditChatMessage,
    ClientWireOp::DeleteChatMessage,
    ClientWireOp::UploadMediaChunk,
    ClientWireOp::FetchMediaChunks,
    ClientWireOp::DiscardMediaUpload,
    ClientWireOp::FetchPrivateData,
    ClientWireOp::StorePrivateData,
    ClientWireOp::ListDevices,
    ClientWireOp::EndDevice,
    ClientWireOp::EndOtherDevices,
    ClientWireOp::ChangeDisplayName,
    ClientWireOp::StartPasswordChange,
    ClientWireOp::FinishPasswordChange,
    ClientWireOp::FetchLoginNotices,
    ClientWireOp::ConfirmLogin,
];

#[tokio::test]
async fn private_operations_reject_missing_forged_and_foreign_sessions() {
    let srv = start().await;
    srv.register("victim").await;
    srv.register("mallory").await;
    let own = format!("Cookie: {}\r\n", srv.cookie_of("mallory"));
    let fake = format!("Cookie: cryptox_session={}\r\n", "ab".repeat(32));
    for op in PRIVATE_OPS {
        // Без cookie, с выдуманной cookie и с настоящей, но чужой
        for headers in ["", fake.as_str(), own.as_str()] {
            let reply = srv
                .proto_with(headers, &to_peer(op, "victim", "mallory"))
                .await;
            assert_eq!(reply.status(), 401, "{op:?} с заголовком {headers:?}");
        }
    }
    assert!(srv.ws("").await.0.contains("401"));
    assert!(srv.ws(&fake).await.0.contains("401"));
}

#[tokio::test]
async fn cross_site_requests_are_rejected() {
    let srv = start().await;
    srv.register("victim").await;
    let cookie = srv.cookie_of("victim");
    let evil = format!("Cookie: {cookie}\r\nOrigin: https://evil.example\r\n");
    let same = format!("Cookie: {cookie}\r\nOrigin: http://127.0.0.1\r\n");
    let state_req = request(ClientWireOp::GetState, "");

    assert_eq!(srv.proto_with(&evil, &state_req).await.status(), 403);
    assert_eq!(srv.proto_with(&same, &state_req).await.status(), 200);
    assert!(srv.ws(&evil).await.0.contains("401"));
    assert!(srv.ws(&same).await.0.contains("101"));
}

#[tokio::test]
async fn cookie_is_protected_and_logout_ends_session() {
    let srv = start().await;
    srv.register("anna").await;
    srv.register("boris").await;
    let reply = srv.login_reply("anna", "").await;
    assert!(reply.head.contains("HttpOnly; SameSite=Strict"));
    assert!(!reply.head.contains("Secure"));
    // Без доверия к прокси заголовок ничего не меняет
    let spoofed = srv
        .login_reply("anna", "X-Forwarded-Proto: https\r\n")
        .await;
    assert!(!spoofed.head.contains("Secure"));

    let headers = format!("Cookie: {}\r\n", reply.cookie().unwrap());
    let me = request(ClientWireOp::GetState, "");
    assert_eq!(srv.proto_with(&headers, &me).await.status(), 200);
    let mut socket = srv.ws(&headers).await.1;
    let _ = socket.drain().await;

    let out = srv
        .raw("POST", "/api/auth/logout", &headers, "text/plain", b"")
        .await;
    assert_eq!(out.status(), 204);
    assert!(out.head.contains("Max-Age=0"));
    assert_eq!(srv.proto_with(&headers, &me).await.status(), 401);

    // Уже открытый сокет закрывается и событий больше не отдает
    socket.send_event("typing", "anna", "boris").await;
    assert!(
        socket.drain().await.2,
        "сокет обязан закрыться после выхода"
    );
    // Сессия на другом устройстве не затронута
    assert!(srv.proto(request(ClientWireOp::GetState, "anna")).await.ok);
}

#[tokio::test]
async fn https_cookies_cannot_be_planted_from_an_insecure_page() {
    const HTTPS: &str = "X-Forwarded-Proto: https\r\n";
    let srv = start_with(|options| options.trust_proxy = true).await;
    srv.register("anna").await;
    let reply = srv.login_reply("anna", HTTPS).await;
    let cookie = reply.cookie().unwrap();
    assert!(cookie.starts_with("__Host-cryptox_session="));
    assert!(reply.head.contains("; Secure"));
    assert!(reply.head.contains("strict-transport-security: max-age="));

    let me = request(ClientWireOp::GetState, "");
    let sent = |cookie: &str| format!("{HTTPS}Cookie: {cookie}\r\n");
    let ok = srv.proto_with(&sent(&cookie), &me).await;
    assert_eq!(ok.status(), 200);
    let planted = cookie.trim_start_matches("__Host-");
    assert_eq!(srv.proto_with(&sent(planted), &me).await.status(), 401);
}

#[tokio::test]
async fn sessions_survive_restart() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("session.redb");
    let srv = start_at(&db).await;
    srv.register("anna").await;
    let cookie = format!("Cookie: {}\r\n", srv.cookie_of("anna"));
    srv.stop().await;

    let srv = start_at(&db).await;
    let me = request(ClientWireOp::GetState, "");
    assert_eq!(srv.proto_with(&cookie, &me).await.status(), 200);
    assert_eq!(srv.login("anna", PASSWORD).await.as_deref(), Ok("anna"));
}

#[tokio::test]
async fn service_token_is_renewed_before_daily_expiry() {
    let srv = start().await;
    srv.register("anna").await;
    let account = srv.state.account("anna").unwrap();
    let before: SignedSessionToken = account.active_token();
    let auth = srv.state.gateway.auth_service();
    let verifier = auth.export_autonomous_verifier();
    let next_day = before.expires_at_ms + 1;
    assert!(verifier.verify_token(&before, next_day).is_err());

    srv.state
        .refresh_service_token("anna", before.issued_at_ms + 1);
    assert_eq!(account.active_token().token_id, before.token_id, "рано");
    srv.state.refresh_service_token("anna", next_day);
    assert!(
        verifier
            .verify_token(&account.active_token(), next_day)
            .is_ok()
    );
}

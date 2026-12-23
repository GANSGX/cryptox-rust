//! Попытки действовать без входа, от чужого имени и с чужого сайта. Каждая обязана быть отклонена.

#![allow(clippy::expect_used, clippy::unwrap_used)]

mod common;

use common::{PASSWORD, request, start};
use cryptox_proto::{ClientWireOp, ClientWireRequestProto, SignedSessionToken};

const PRIVATE_OPS: [ClientWireOp; 12] = [
    ClientWireOp::GetState,
    ClientWireOp::SearchDirectory,
    ClientWireOp::SendChatMessage,
    ClientWireOp::FetchChatHistory,
    ClientWireOp::MarkChatRead,
    ClientWireOp::CloudSyncNewDevice,
    ClientWireOp::EditChatMessage,
    ClientWireOp::DeleteChatMessage,
    ClientWireOp::SearchChatMessages,
    ClientWireOp::UploadVoiceChunk,
    ClientWireOp::FetchVoiceChunks,
    ClientWireOp::DiscardVoiceUpload,
];

const PRIVATE_JSON: [(&str, &str, &str); 6] = [
    ("GET", "/api/state", ""),
    ("GET", "/api/search?caller=victim&q=a", ""),
    ("GET", "/api/chat/history?caller=victim&peer=mallory", ""),
    (
        "POST",
        "/api/chat/send",
        r#"{"sender_username":"victim","recipient_username":"mallory","plaintext":"x"}"#,
    ),
    (
        "POST",
        "/api/chat/mark-read",
        r#"{"reader_username":"victim","peer_username":"mallory"}"#,
    ),
    (
        "POST",
        "/api/cloud-sync-new-device",
        r#"{"username":"victim"}"#,
    ),
];

fn op_as(op: ClientWireOp, caller: &str, peer: &str) -> ClientWireRequestProto {
    ClientWireRequestProto {
        peer_username: peer.to_string(),
        plaintext_message: "forged".to_string(),
        ..request(op, caller)
    }
}

#[tokio::test]
async fn private_routes_reject_missing_forged_and_foreign_sessions() {
    let srv = start(None, false).await;
    srv.register("victim").await;
    srv.register("mallory").await;
    let own = format!("Cookie: {}\r\n", srv.cookie_of("mallory"));
    let fake = format!("Cookie: cryptox_session={}\r\n", "ab".repeat(32));

    for op in PRIVATE_OPS {
        // Без cookie, с выдуманной cookie и с настоящей, но чужой
        for headers in ["", fake.as_str(), own.as_str()] {
            let reply = srv
                .proto_with(headers, &op_as(op, "victim", "mallory"))
                .await;
            assert_eq!(reply.status(), 401, "{op:?} с заголовком {headers:?}");
        }
    }
    for (method, path, body) in PRIVATE_JSON {
        let anon = srv
            .raw(method, path, "", "application/json", body.as_bytes())
            .await;
        assert_eq!(anon.status(), 401, "{path}");
        if path != "/api/state" {
            let foreign = srv
                .raw(method, path, &own, "application/json", body.as_bytes())
                .await;
            assert_eq!(foreign.status(), 403, "{path}");
        }
    }
    assert!(srv.ws("").await.0.contains("401"));
    assert!(srv.ws(&fake).await.0.contains("401"));

    // Владелец при этом работает как обычно, а подделок в истории нет
    assert!(srv.send("victim", "mallory", "настоящее").await.ok);
    let hist = srv.history("mallory", "victim").await;
    assert_eq!(hist.messages.len(), 1);
    assert_eq!(hist.messages[0].decrypted_text, "настоящее");
}

#[tokio::test]
async fn cross_site_requests_are_rejected() {
    let srv = start(None, false).await;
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
    let srv = start(None, false).await;
    srv.register("anna").await;
    let login = ClientWireRequestProto {
        password: PASSWORD.to_string(),
        ..request(ClientWireOp::Login, "anna")
    };
    let reply = srv.proto_with("", &login).await;
    assert!(reply.head.contains("HttpOnly; SameSite=Strict"));
    assert!(!reply.head.contains("Secure"));
    let https = srv.proto_with("X-Forwarded-Proto: https\r\n", &login).await;
    assert!(https.head.contains("; Secure"));

    let wrong = ClientWireRequestProto {
        password: "WrongPass#907".to_string(),
        ..request(ClientWireOp::Login, "anna")
    };
    assert!(srv.proto_with("", &wrong).await.cookie().is_none());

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
    socket.send_event("typing", "anna", "alice_ceo").await;
    assert!(
        socket.drain().await.2,
        "сокет обязан закрыться после выхода"
    );

    // Сессия на другом устройстве не затронута
    assert!(srv.proto(request(ClientWireOp::GetState, "anna")).await.ok);
}

#[tokio::test]
async fn password_recovery_ends_old_sessions_and_survives_restart() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("recovery.redb");
    let new_password = "OtherPass#806";

    let srv = start(Some(&db), false).await;
    let recovery_key = srv.register("anna").await.recovery_key;
    assert!(srv.send("anna", "alice_ceo", "до сброса").await.ok);
    let old = format!("Cookie: {}\r\n", srv.cookie_of("anna"));

    let weak = ClientWireRequestProto {
        recovery_key: recovery_key.clone(),
        password: "simple".to_string(),
        ..request(ClientWireOp::RecoverPassword, "anna")
    };
    assert!(
        !srv.proto(weak).await.ok,
        "слабый пароль обязан отклоняться"
    );

    let recover = ClientWireRequestProto {
        recovery_key,
        password: new_password.to_string(),
        ..request(ClientWireOp::RecoverPassword, "anna")
    };
    assert!(srv.proto(recover).await.ok);
    let me = request(ClientWireOp::GetState, "");
    assert_eq!(srv.proto_with(&old, &me).await.status(), 401);
    srv.stop().await;

    let srv = start(Some(&db), false).await;
    let login = srv.login("anna", new_password).await;
    assert!(login.ok, "вход после перезапуска: {}", login.error_message);
    assert!(!srv.login("anna", PASSWORD).await.ok);
    // Неудачный вход не выдает cookie, поэтому прежняя сессия продолжает работать
    let hist = srv.history("anna", "alice_ceo").await;
    assert_eq!(hist.messages[0].decrypted_text, "до сброса");
}

#[tokio::test]
async fn sso_without_provider_and_diagnostics_are_closed() {
    let srv = start(None, false).await;
    srv.register("victim").await;
    let sso = ClientWireRequestProto {
        email: "victim@mail.ru".to_string(),
        domain: "mail.ru".to_string(),
        ..request(ClientWireOp::SsoLogin, "victim")
    };
    let reply = srv.proto_with("", &sso).await;
    assert!(reply.cookie().is_none());

    for path in [
        "/api/chaos/toggle",
        "/api/status/probe-hotpath",
        "/api/status/simulate-attack",
        "/api/auth/sso",
    ] {
        let body = br#"{"service":"auth","outage":true}"#;
        let reply = srv.raw("POST", path, "", "application/json", body).await;
        assert_eq!(reply.status(), 404, "{path}");
    }

    // Пустой пароль больше не заменяется общеизвестным демонстрационным
    let empty = srv
        .json(
            "",
            "POST",
            "/api/register",
            Some(r#"{"username":"nopass","display_name":"N"}"#),
        )
        .await;
    assert!(empty.contains("400 Bad Request"), "{empty}");
}

#[tokio::test]
async fn service_token_is_renewed_before_daily_expiry() {
    let srv = start(None, false).await;
    srv.register("anna").await;
    let token = |s: &common::TestServer| -> SignedSessionToken {
        s.state.client_enclaves.get("anna").unwrap().active_token()
    };
    let before = token(&srv);
    let verifier = srv
        .state
        .gateway
        .auth_service()
        .export_autonomous_verifier();
    let next_day = before.expires_at_ms + 1;
    assert!(verifier.verify_token(&before, next_day).is_err());

    srv.state
        .refresh_service_token("anna", before.issued_at_ms + 1);
    assert_eq!(token(&srv).token_id, before.token_id, "рано продлевать");
    srv.state.refresh_service_token("anna", next_day);
    assert!(verifier.verify_token(&token(&srv), next_day).is_ok());
}

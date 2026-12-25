//! Регистрация, вход и восстановление: сервер не видит ни пароля, ни ключа восстановления.

#![allow(clippy::expect_used, clippy::unwrap_used)]

mod common;

use common::{
    device::{PASSWORD, to_peer},
    request, start, start_at, start_with,
};
use cryptox_e2ee::password::Login;
use cryptox_proto::{
    AuthRequestProto, ClientWireOp, ClientWireRequestProto, ClientWireResponseProto,
    CredentialKind, EncryptedVaultBlob,
};
use prost::Message;

const NEW_PASSWORD: &str = "OtherPass#806";

fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    haystack.windows(needle.len()).any(|part| part == needle)
}

#[tokio::test]
async fn login_works_by_name_and_email_and_secrets_never_leave_the_device() {
    let srv = start().await;
    let recovery_key = srv.register("anna").await;
    let master = *srv.keys_of("anna").master_secret();
    for login in ["anna", "@Anna", "anna@mail.ru", "ANNA@mail.ru"] {
        assert_eq!(srv.login(login, PASSWORD).await.as_deref(), Ok("anna"));
        assert_eq!(srv.keys_of("anna").master_secret(), &master);
    }
    assert!(srv.login("anna", "").await.is_err());
    assert!(srv.login("anna", "WrongPass#907").await.is_err());
    srv.recover("anna", &recovery_key, NEW_PASSWORD)
        .await
        .unwrap();

    let sent = srv.sent.lock().unwrap();
    let typed = recovery_key.replace('-', "");
    for secret in [
        PASSWORD.as_bytes(),
        NEW_PASSWORD.as_bytes(),
        recovery_key.as_bytes(),
        typed.as_bytes(),
        &typed.as_bytes()[2..],
        &master,
    ] {
        assert!(!contains(&sent, secret), "секрет ушел на сервер");
    }
}

#[tokio::test]
async fn recovery_replaces_the_password_ends_sessions_and_survives_restart() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("recovery.redb");
    let srv = start_at(&db).await;
    let recovery_key = srv.register("anna").await;
    srv.register("boris").await;
    srv.send("anna", "boris", "до сброса").await;
    let old = format!("Cookie: {}\r\n", srv.cookie_of("anna"));

    let wrong = "CX-AAAA-BBBB-CCCC-DDDD";
    assert!(srv.recover("anna", wrong, NEW_PASSWORD).await.is_err());
    srv.recover("anna", &recovery_key, NEW_PASSWORD)
        .await
        .unwrap();
    let me = request(ClientWireOp::GetState, "");
    assert_eq!(srv.proto_with(&old, &me).await.status(), 401);
    srv.stop().await;

    let srv = start_at(&db).await;
    assert!(srv.login("anna", PASSWORD).await.is_err());
    srv.login("anna", NEW_PASSWORD).await.unwrap();
    assert_eq!(srv.history("anna", "boris").await[0].text, "до сброса");
    // Ключ восстановления остается прежним
    srv.recover("anna", &recovery_key, PASSWORD).await.unwrap();
}

#[tokio::test]
async fn a_login_started_before_the_reset_cannot_finish_after_it() {
    let srv = start().await;
    let recovery_key = srv.register("anna").await;
    let password = CredentialKind::Password;
    let (_, stolen) = srv.prove("anna", password, PASSWORD).await.unwrap();
    // Второе разрешение на сброс тоже получено заранее
    let recovery = CredentialKind::RecoveryKey;
    let (_, ticket) = srv.prove("anna", recovery, &recovery_key).await.unwrap();
    let finish = |auth: AuthRequestProto| ClientWireRequestProto {
        auth: Some(auth),
        ..request(ClientWireOp::FinishLogin, "anna")
    };
    let ticket = srv.proto(finish(ticket)).await.auth.unwrap().login_id;

    srv.recover("anna", &recovery_key, NEW_PASSWORD)
        .await
        .unwrap();
    let reply = srv.proto_with("", &finish(stolen)).await;
    let done = ClientWireResponseProto::decode(reply.body.as_slice()).unwrap();
    assert!(!done.ok && done.auth.is_none());
    assert!(reply.cookie().is_none() && reply.device_cookie().is_none());
    let keys = srv.keys_of("anna").rotate().unwrap();
    let late = srv
        .prepare_reset("anna", &keys, &recovery_key, PASSWORD, ticket)
        .await;
    assert!(late.is_err(), "прежнее разрешение осталось в силе");
    srv.login("anna", NEW_PASSWORD).await.unwrap();
}

#[tokio::test]
async fn an_email_does_not_reveal_its_owner() {
    let srv = start().await;
    srv.register("anna").await;
    srv.register("mallory").await;
    for op in [
        ClientWireOp::FetchChatKeys,
        ClientWireOp::FetchKeyLog,
        ClientWireOp::FetchChatHistory,
    ] {
        let resp = srv.proto(to_peer(op, "mallory", "anna@mail.ru")).await;
        assert!(!resp.ok && resp.username.is_empty(), "{op:?}");
        assert!(resp.public_keys.is_none(), "{op:?}");
        assert!(
            srv.proto(to_peer(op, "mallory", "@Anna")).await.ok,
            "{op:?}"
        );
    }
}

#[tokio::test]
async fn password_reset_needs_a_fresh_ticket() {
    let srv = start().await;
    srv.register("anna").await;
    let cookie = srv.cookie_of("anna");
    for login_id in [Vec::new(), vec![7; 32]] {
        for op in [
            ClientWireOp::StartPasswordReset,
            ClientWireOp::FinishPasswordReset,
        ] {
            let resp = srv
                .proto(ClientWireRequestProto {
                    auth: Some(AuthRequestProto {
                        login_id: login_id.clone(),
                        password_vault: Some(EncryptedVaultBlob::default()),
                        ..AuthRequestProto::default()
                    }),
                    ..request(op, "anna")
                })
                .await;
            assert!(!resp.ok, "{op:?}");
        }
    }
    assert_eq!(srv.cookie_of("anna"), cookie);
}

#[tokio::test]
async fn a_proof_works_once_and_only_for_its_own_login() {
    let srv = start().await;
    srv.register("anna").await;
    srv.register("boris").await;
    let kind = CredentialKind::Password;
    let (_, anna) = srv.prove("anna", kind, PASSWORD).await.unwrap();
    let (_, boris) = srv.prove("boris", kind, PASSWORD).await.unwrap();
    let finish = |login_id: &[u8], proof: &[u8]| ClientWireRequestProto {
        auth: Some(AuthRequestProto {
            login_id: login_id.to_vec(),
            opaque_message: proof.to_vec(),
            ..AuthRequestProto::default()
        }),
        ..request(ClientWireOp::FinishLogin, "anna")
    };
    // Доказательство одного входа не подходит к другому
    let mixed = finish(&boris.login_id, &anna.opaque_message);
    assert!(srv.proto_with("", &mixed).await.cookie().is_none());
    let good = finish(&anna.login_id, &anna.opaque_message);
    assert!(srv.proto_with("", &good).await.cookie().is_some());
    assert!(srv.proto_with("", &good).await.cookie().is_none(), "повтор");
}

#[tokio::test]
async fn guessing_is_limited_and_errors_do_not_reveal_accounts() {
    let srv = start_with(|options| options.auth_attempts_per_minute = 12).await;
    let recovery_key = srv.register("anna").await;
    let wrong = srv.login("anna", "WrongPass#907").await.unwrap_err();
    let missing = srv.login("nobody", "WrongPass#907").await.unwrap_err();
    assert_eq!(wrong, missing);

    // Пять попыток на пароль, дальше пауза даже для верного
    for _ in 0..4 {
        assert_eq!(srv.login("anna", "WrongPass#907").await.unwrap_err(), wrong);
    }
    let locked = srv.login("anna", PASSWORD).await.unwrap_err();
    assert!(locked.contains("через 5 мин"), "{locked}");
    // Перебор пароля не мешает владельцу восстановить доступ
    srv.recover("anna", &recovery_key, NEW_PASSWORD)
        .await
        .unwrap();
    srv.login("anna", NEW_PASSWORD).await.unwrap();

    let limited = loop {
        let error = srv.login("nobody", PASSWORD).await.unwrap_err();
        if error.contains("Подождите минуту") {
            break error;
        }
    };
    assert!(limited.contains("много попыток"));
}

#[tokio::test]
async fn a_stranger_cannot_lock_the_owner_out() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("device.redb");
    let srv = start_at(&db).await;
    srv.register("anna").await;
    srv.register("boris").await;
    let known = srv.login_reply("anna", "").await.device_cookie().unwrap();
    let foreign = srv.login_reply("boris", "").await.device_cookie().unwrap();
    for _ in 0..8 {
        assert!(srv.login("anna", "WrongPass#907").await.is_err());
    }
    // Метка устройства переживает перезапуск, а счетчик нет, поэтому атака повторяется
    srv.stop().await;
    let srv = start_at(&db).await;
    for _ in 0..8 {
        assert!(srv.login("anna", "WrongPass#907").await.is_err());
    }
    let start = |cookie: &str| {
        let (_, message) = Login::start(CredentialKind::Password, PASSWORD).unwrap();
        let headers = format!("Cookie: {cookie}\r\n");
        let body = ClientWireRequestProto {
            auth: Some(AuthRequestProto {
                opaque_message: message,
                ..AuthRequestProto::default()
            }),
            ..request(ClientWireOp::StartLogin, "anna")
        };
        (headers, body)
    };
    for (cookie, is_open) in [("", false), (&*foreign, false), (&*known, true)] {
        let (headers, body) = start(cookie);
        let reply = srv.proto_with(&headers, &body).await;
        let resp = ClientWireResponseProto::decode(reply.body.as_slice()).unwrap();
        assert_eq!(resp.ok, is_open, "{cookie}");
    }
}

#[tokio::test]
async fn names_and_emails_are_unique_and_checked() {
    let srv = start().await;
    srv.register("anna").await;
    assert!(srv.try_register("anna", "").await.is_err());
    assert!(srv.try_register("fake_anna", "ANNA@mail.ru").await.is_err());
    for bad in ["ab", "имя", "with space", "a-b-c", &"x".repeat(33)] {
        assert!(srv.try_register(bad, "").await.is_err(), "{bad}");
    }
    assert!(srv.try_register("boris", "not-an-email").await.is_err());
    // Почта необязательна
    srv.try_register("boris", "").await.unwrap();
    for (name, is_free) in [("anna", false), ("Anna", false), ("vera", true)] {
        let resp = srv.proto(request(ClientWireOp::CheckUsername, name)).await;
        assert_eq!(resp.ok, is_free, "{name}");
    }
}

#[tokio::test]
async fn sso_without_a_provider_and_diagnostics_are_closed() {
    let srv = start().await;
    srv.register("victim").await;
    let reply = srv
        .proto_with("", &request(ClientWireOp::SsoLogin, "victim@mail.ru"))
        .await;
    assert!(reply.cookie().is_none());
    for path in [
        "/api/chaos/toggle",
        "/api/status/simulate-attack",
        "/api/state",
        "/api/register",
        "/api/chat/send",
        "/rpc/v1/protobuf",
    ] {
        let body = br#"{"service":"auth","outage":true}"#;
        let reply = srv.raw("POST", path, "", "application/json", body).await;
        assert_eq!(reply.status(), 404, "{path}");
        assert_eq!(srv.admin("POST", path, "").await.status(), 404, "{path}");
    }
    for path in ["/status", "/api/status/overview", "/metrics", "/readyz"] {
        let reply = srv.raw("GET", path, "", "text/plain", b"").await;
        assert_eq!(reply.status(), 404, "снаружи {path}");
        assert_eq!(srv.admin("GET", path, "").await.status(), 200, "{path}");
    }
    let health = srv.raw("GET", "/healthz", "", "text/plain", b"").await;
    assert_eq!(health.body, b"ok");
}

#[tokio::test]
async fn an_account_needs_private_data_and_an_honest_name() {
    let srv = start().await;
    let prepare = async || srv.prepare_register("anna", "").await.unwrap();
    let (_, mut request, _) = prepare().await;
    request.private_data = None;
    assert!(!srv.proto(request).await.ok);
    let (_, mut request, _) = prepare().await;
    request.private_data.as_mut().unwrap().vault_version = 2;
    assert!(!srv.proto(request).await.ok);
    // Переворот текста, невидимый пробел, перевод строки и имя без единого видимого знака
    for name in ["Ann\u{202E}a", "An\u{200B}na", "Anna\nadmin", "\u{3164}"] {
        let (_, mut request, _) = prepare().await;
        request.auth.as_mut().unwrap().display_name = name.to_string();
        assert!(!srv.proto(request).await.ok, "{name:?}");
    }
    // Неудачные попытки не заняли имя, а составные эмодзи в имени разрешены
    let (_, mut request, _) = prepare().await;
    let name = "Анна \u{1F469}\u{200D}\u{1F4BB}";
    request.auth.as_mut().unwrap().display_name = name.to_string();
    let done = srv.proto(request).await;
    assert!(done.ok, "{}", done.error_message);
    assert_eq!(done.display_name, name);
}

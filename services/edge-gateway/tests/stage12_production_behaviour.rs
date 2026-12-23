//! Поведение боевой конфигурации: перезапуск, лимиты, постраничная история, непрочитанные.

#![allow(clippy::expect_used, clippy::unwrap_used)]

mod common;

use common::{PASSWORD, TestServer, options, request, start, start_with};
use cryptox_core::Argon2Profile;
use cryptox_proto::{ClientWireOp, ClientWireRequestProto, ClientWireResponseProto};
use edge_gateway::state::StateOptions;

async fn page(srv: &TestServer, before: &str, limit: u32) -> ClientWireResponseProto {
    let resp = srv
        .proto(ClientWireRequestProto {
            peer_username: "boris".to_string(),
            before_message_id_short: before.to_string(),
            limit,
            ..request(ClientWireOp::FetchChatHistory, "anna")
        })
        .await;
    assert!(resp.ok, "{}", resp.error_message);
    resp
}

async fn chats(srv: &TestServer, user: &str) -> ClientWireResponseProto {
    srv.proto(request(ClientWireOp::SearchDirectory, user))
        .await
}

async fn change(srv: &TestServer, op: ClientWireOp, id: &str, text: &str) {
    let resp = srv
        .proto(ClientWireRequestProto {
            peer_username: "boris".to_string(),
            target_message_id_short: id.to_string(),
            plaintext_message: text.to_string(),
            delete_for_everyone: true,
            ..request(op, "anna")
        })
        .await;
    assert!(resp.ok, "{op:?}: {}", resp.error_message);
}

/// Собирает весь чат страницами от новых к старым.
async fn whole_chat(srv: &TestServer) -> Vec<(String, String)> {
    let (mut all, mut cursor) = (Vec::new(), String::new());
    loop {
        let resp = page(srv, &cursor, 40).await;
        let mut chunk: Vec<_> = resp
            .messages
            .into_iter()
            .map(|m| (m.message_id_short, m.decrypted_text))
            .collect();
        chunk.append(&mut all);
        all = chunk;
        if !resp.has_more {
            return all;
        }
        cursor = resp.next_before_message_id_short;
    }
}

#[tokio::test]
async fn long_chat_is_paged_and_old_messages_stay_editable() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("paging.redb");
    let srv = start(Some(&db), false).await;
    srv.register("anna").await;
    srv.register("boris").await;
    // Больше, чем помещается в память одного чата, поэтому начало читается с диска
    for n in 0..300 {
        assert!(srv.send("anna", "boris", &format!("m{n}")).await.ok);
    }

    let all = whole_chat(&srv).await;
    let texts: Vec<_> = all.iter().map(|(_, t)| t.clone()).collect();
    let expected: Vec<_> = (0..300).map(|n| format!("m{n}")).collect();
    assert_eq!(texts, expected);

    change(&srv, ClientWireOp::EditChatMessage, &all[3].0, "правка").await;
    change(&srv, ClientWireOp::DeleteChatMessage, &all[5].0, "").await;
    let mut wanted = expected;
    wanted[3] = "правка".to_string();
    wanted.remove(5);
    let texts: Vec<_> = whole_chat(&srv).await.into_iter().map(|(_, t)| t).collect();
    assert_eq!(texts, wanted);
    srv.stop().await;

    let srv = start(Some(&db), false).await;
    assert!(srv.login("anna", PASSWORD).await.ok);
    let texts: Vec<_> = whole_chat(&srv).await.into_iter().map(|(_, t)| t).collect();
    assert_eq!(texts, wanted, "после перезапуска");
}

#[tokio::test]
async fn chat_list_shows_last_message_and_unread_count() {
    let srv = start(None, false).await;
    for user in ["anna", "boris", "vera"] {
        srv.register(user).await;
    }
    for text in ["раз", "два", "три"] {
        assert!(srv.send("anna", "boris", text).await.ok);
    }
    let boris = chats(&srv, "boris").await.peers;
    assert_eq!(boris.len(), 1, "посторонние в списке чатов: {boris:?}");
    assert_eq!(boris[0].username, "anna");
    assert_eq!(boris[0].unread_count, 3);
    let last = boris[0].last_message.as_ref().unwrap();
    assert_eq!(last.decrypted_text, "три");
    assert_eq!(chats(&srv, "anna").await.peers[0].unread_count, 0);
    assert!(chats(&srv, "vera").await.peers.is_empty());

    let read = ClientWireRequestProto {
        peer_username: "anna".to_string(),
        ..request(ClientWireOp::MarkChatRead, "boris")
    };
    assert!(srv.proto(read).await.ok);
    assert_eq!(chats(&srv, "boris").await.peers[0].unread_count, 0);
    let mine = chats(&srv, "anna").await.peers;
    assert!(mine[0].last_message.as_ref().unwrap().is_read_by_peer);
}

#[tokio::test]
async fn session_survives_restart_and_weak_hash_is_upgraded() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("session.redb");
    let srv = start(Some(&db), false).await;
    srv.register("anna").await;
    let cookie = format!("Cookie: {}\r\n", srv.cookie_of("anna"));
    srv.stop().await;

    let stronger = Argon2Profile {
        m_cost_kib: 8_192,
        t_cost: 2,
        p_cost: 1,
    };
    let srv = start_with(StateOptions {
        password_profile: stronger,
        ..options(Some(&db), false)
    })
    .await;
    let me = request(ClientWireOp::GetState, "");
    assert_eq!(srv.proto_with(&cookie, &me).await.status(), 200);

    let cost = |srv: &TestServer| {
        let account = srv.state.persisted_accounts.get("anna").unwrap();
        account
            .password_vault_blob
            .as_ref()
            .unwrap()
            .argon2_m_cost_kib
    };
    assert_eq!(cost(&srv), 4_096);
    assert!(srv.login("anna", PASSWORD).await.ok);
    assert_eq!(cost(&srv), 8_192);
    srv.stop().await;

    let srv = start(Some(&db), false).await;
    assert!(srv.login("anna", PASSWORD).await.ok, "вход после усиления");
}

#[tokio::test]
async fn password_guessing_is_limited_and_errors_do_not_reveal_accounts() {
    let srv = start_with(StateOptions {
        auth_attempts_per_minute: 6,
        ..options(None, false)
    })
    .await;
    srv.register("anna").await;
    let wrong = srv.login("anna", "WrongPass#907").await.error_message;
    let missing = srv.login("nobody", "WrongPass#907").await.error_message;
    assert_eq!(wrong, missing);
    for _ in 0..3 {
        srv.login("nobody", "WrongPass#907").await;
    }
    let limited = srv.login("anna", PASSWORD).await;
    assert!(!limited.ok);
    assert!(limited.error_message.contains("много попыток"));
}

#[tokio::test]
async fn one_email_belongs_to_one_account() {
    let srv = start(None, false).await;
    srv.register("anna").await;
    let second = srv
        .proto(ClientWireRequestProto {
            display_name: "Лже-Анна".to_string(),
            email: "ANNA@mail.ru".to_string(),
            password: PASSWORD.to_string(),
            ..request(ClientWireOp::Register, "fake_anna")
        })
        .await;
    assert!(!second.ok);
    let login = srv.login("anna@mail.ru", PASSWORD).await;
    assert_eq!(login.username, "anna");
}

#[tokio::test]
async fn default_configuration_has_no_demo_accounts_or_diagnostics() {
    let defaults = StateOptions::default();
    assert!(!defaults.demo_accounts && !defaults.diagnostics && !defaults.trust_proxy);
    let srv = start_with(StateOptions {
        password_profile: Argon2Profile::interactive_fast(),
        ..defaults
    })
    .await;
    assert!(srv.state.client_enclaves.is_empty());
    let login = srv.login("alice_ceo", "CryptoX#Enterprise#2026").await;
    assert!(!login.ok);
    let rpc = srv
        .raw(
            "POST",
            "/rpc/v1/protobuf",
            "",
            "application/x-protobuf",
            b"",
        )
        .await;
    assert_eq!(rpc.status(), 404);
}

#[tokio::test]
async fn pages_carry_strict_headers_and_are_cached_by_etag() {
    let srv = start(None, false).await;
    let first = srv.raw("GET", "/", "", "text/plain", b"").await;
    assert_eq!(first.status(), 200);
    for expected in [
        "content-security-policy: default-src 'none'; script-src 'sha256-",
        "frame-ancestors 'none'",
        "x-content-type-options: nosniff",
        "x-frame-options: DENY",
    ] {
        assert!(first.head.contains(expected), "{expected}\n{}", first.head);
    }
    assert!(!first.head.contains("unsafe-eval"));
    let html = String::from_utf8_lossy(&first.body).to_string();
    for external in ["https://fonts.googleapis.com", "https://fonts.gstatic.com"] {
        assert!(!html.contains(external), "страница ходит на {external}");
    }
    let etag = first
        .head
        .lines()
        .find_map(|l| l.strip_prefix("etag: "))
        .unwrap()
        .to_string();
    let again = srv
        .raw(
            "GET",
            "/",
            &format!("If-None-Match: {etag}\r\n"),
            "text/plain",
            b"",
        )
        .await;
    assert_eq!(again.status(), 304);
    assert!(again.body.is_empty());
}

//! Поведение боевой конфигурации: постраничная история, непрочитанные, поиск людей, страницы.

#![allow(clippy::expect_used, clippy::unwrap_used)]

mod common;

use common::{
    TestServer,
    device::{PASSWORD, clock, to_peer},
    request, start, start_at, start_with,
};
use cryptox_e2ee::{KeyChain, open_chat_key, open_message};
use cryptox_proto::{ClientDirectoryPeerProto, ClientWireOp, ClientWireRequestProto};
use embedded_page::OwnHosts;

async fn chats(srv: &TestServer, user: &str, query: &str) -> Vec<ClientDirectoryPeerProto> {
    let resp = srv
        .proto(ClientWireRequestProto {
            search_query: query.to_string(),
            include_keys: true,
            ..request(ClientWireOp::SearchDirectory, user)
        })
        .await;
    assert!(resp.ok, "{}", resp.error_message);
    resp.peers
}

/// Собирает весь чат страницами от новых к старым.
async fn whole_chat(srv: &TestServer) -> Vec<common::device::Shown> {
    let (mut all, mut cursor) = (Vec::new(), String::new());
    loop {
        let (mut page, resp) = srv.page("anna", "boris", &cursor, 40).await;
        page.append(&mut all);
        all = page;
        if !resp.has_more {
            return all;
        }
        cursor = resp.next_before_message_id;
    }
}

fn texts(all: &[common::device::Shown]) -> Vec<String> {
    all.iter().map(|m| m.text.clone()).collect()
}

#[tokio::test]
async fn long_chat_is_paged_and_old_messages_stay_editable() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("paging.redb");
    let srv = start_at(&db).await;
    srv.register("anna").await;
    srv.register("boris").await;
    let chat = srv.ready_chat("anna", "boris").await;
    // Без ответа собеседника столько сообщений подряд сервер не принял бы
    srv.send("boris", "anna", "m0").await;
    for n in 1..300 {
        let envelope = chat.seal(&format!("m{n}"), Vec::new(), None, clock());
        assert!(srv.send_envelope("anna", "boris", envelope).await.ok);
    }
    let all = whole_chat(&srv).await;
    let mut wanted: Vec<_> = (0..300).map(|n| format!("m{n}")).collect();
    assert_eq!(texts(&all), wanted);

    assert!(srv.edit("anna", "boris", &all[3].envelope, "правка").await);
    assert!(srv.delete("anna", "boris", &all[5].id, true).await);
    wanted[3] = "правка".to_string();
    wanted.remove(5);
    assert_eq!(texts(&whole_chat(&srv).await), wanted);
    srv.stop().await;

    let srv = start_at(&db).await;
    srv.login("anna", PASSWORD).await.unwrap();
    assert_eq!(texts(&whole_chat(&srv).await), wanted, "после перезапуска");
}

#[tokio::test]
async fn chat_list_shows_last_message_and_unread_count() {
    let srv = start().await;
    for user in ["anna", "boris", "vera"] {
        srv.register(user).await;
    }
    for text in ["раз", "два", "три"] {
        srv.send("anna", "boris", text).await;
    }
    let boris = chats(&srv, "boris", "").await;
    assert_eq!(boris.len(), 1, "посторонние в списке чатов: {boris:?}");
    assert_eq!(boris[0].username, "anna");
    assert_eq!(boris[0].unread_count, 3);
    // Превью открывается без дополнительных запросов
    let me = srv.keys_of("boris");
    let peer = KeyChain::verify(boris[0].public_keys.as_ref().unwrap()).unwrap();
    let key = open_chat_key(&me, &peer, boris[0].last_message_key.as_ref().unwrap()).unwrap();
    let last = boris[0].last_message.as_ref().unwrap();
    let text = open_message(&key, last.envelope.as_ref().unwrap()).unwrap();
    assert_eq!(text, "три".as_bytes());
    assert_eq!(chats(&srv, "anna", "").await[0].unread_count, 0);
    assert!(chats(&srv, "vera", "").await.is_empty());

    let read = to_peer(ClientWireOp::MarkChatRead, "boris", "anna");
    assert!(srv.proto(read).await.ok);
    assert_eq!(chats(&srv, "boris", "").await[0].unread_count, 0);
    let mine = chats(&srv, "anna", "").await;
    assert!(mine[0].last_message.as_ref().unwrap().is_read_by_peer);
    let history = srv.history("anna", "boris").await;
    assert!(history.iter().all(|m| m.is_read_by_peer));
}

#[tokio::test]
async fn strangers_are_found_only_by_username() {
    let srv = start().await;
    for user in ["anna", "boris", "borislav"] {
        srv.register(user).await;
    }
    let names = |peers: Vec<ClientDirectoryPeerProto>| -> Vec<String> {
        peers.into_iter().map(|p| p.username).collect()
    };
    let mut found = names(chats(&srv, "anna", "@bor").await);
    found.sort();
    assert_eq!(found, ["boris", "borislav"]);
    assert!(chats(&srv, "anna", "anna").await.is_empty(), "сам себя");
    assert!(chats(&srv, "anna", "Борис").await.is_empty());
    let own = to_peer(ClientWireOp::FetchChatKeys, "anna", "anna");
    assert!(!srv.proto(own).await.ok, "чат с собой");
}

#[tokio::test]
async fn pages_carry_strict_headers_and_are_cached_by_etag() {
    let srv = start().await;
    for (path, kind) in [("/", "text/html"), ("/e2ee.wasm", "application/wasm")] {
        let first = srv.raw("GET", path, "", "text/plain", b"").await;
        assert_eq!(first.status(), 200, "{path}");
        assert!(first.head.contains(kind), "{path}\n{}", first.head);
        assert!(first.head.contains("x-content-type-options: nosniff"));
        let etag = first
            .head
            .lines()
            .find_map(|l| l.strip_prefix("etag: "))
            .unwrap();
        let known = format!("If-None-Match: {etag}\r\n");
        let again = srv.raw("GET", path, &known, "text/plain", b"").await;
        assert_eq!(again.status(), 304, "{path}");
        assert!(again.body.is_empty());
    }
    let page = srv.raw("GET", "/auth", "", "text/plain", b"").await;
    for expected in [
        "content-security-policy: default-src 'none'; script-src 'sha256-",
        "'wasm-unsafe-eval'",
        "frame-ancestors 'none'",
        "x-frame-options: DENY",
    ] {
        assert!(page.head.contains(expected), "{expected}\n{}", page.head);
    }
    assert!(!page.head.contains("'unsafe-eval'"));
    let html = String::from_utf8_lossy(&page.body);
    for external in ["https://fonts.googleapis.com", "https://fonts.gstatic.com"] {
        assert!(!html.contains(external), "страница ходит на {external}");
    }
}

/// Чужая страница может направить имя своего сайта на этот компьютер и прочитать ответ.
#[tokio::test]
async fn the_internal_address_answers_only_to_its_own_names() {
    let srv = start_with(|options| options.admin_hosts = OwnHosts::new("inside.example")).await;
    for (host, status) in [
        ("evil.example:9090", 421),
        ("inside.example:9090", 200),
        ("host.docker.internal:9090", 200),
    ] {
        let headers = format!("Host: {host}\r\n");
        let reply = srv.admin_with(&headers, "GET", "/metrics").await;
        assert_eq!(reply.status(), status, "{host}");
        assert_eq!(reply.text().contains("cryptox_"), status == 200, "{host}");
    }
}

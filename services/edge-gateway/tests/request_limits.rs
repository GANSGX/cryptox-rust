//! Поток запросов от одного клиента упирается в предел и не мешает остальным.

#![allow(clippy::expect_used, clippy::unwrap_used)]

mod common;

use common::{TestServer, device::PASSWORD, request, start};
use cryptox_proto::{ClientWireOp, ClientWireRequestProto};

async fn search(srv: &TestServer, user: &str, query: &str) -> String {
    let resp = srv
        .proto(ClientWireRequestProto {
            search_query: query.to_string(),
            ..request(ClientWireOp::SearchDirectory, user)
        })
        .await;
    resp.error_message
}

#[tokio::test]
async fn nobody_can_dump_the_user_list_and_chats_keep_working() {
    let srv = start().await;
    srv.register("anna").await;
    srv.register("boris").await;
    let mut passed = 0;
    let refused = loop {
        let error = search(&srv, "anna", "bor").await;
        if !error.is_empty() {
            break error;
        }
        passed += 1;
        assert!(passed < 200, "поиск не ограничен");
    };
    assert!(
        passed >= 60 && refused.contains("Слишком много"),
        "{passed} {refused}"
    );

    // Остальное у нее и у других работает
    assert_eq!(search(&srv, "anna", "").await, "");
    srv.send("anna", "boris", "привет").await;
    assert_eq!(search(&srv, "boris", "ann").await, "");
    let metrics = srv.admin("GET", "/metrics", "").await.text();
    assert!(
        metrics.contains("cryptox_requests_rejected_total 1\n"),
        "{metrics}"
    );
}

#[tokio::test]
async fn checking_names_is_limited_apart_from_sign_in() {
    let srv = start().await;
    srv.register("anna").await;
    let mut passed = 0;
    while srv
        .proto(request(ClientWireOp::CheckUsername, "vera"))
        .await
        .ok
    {
        passed += 1;
        assert!(passed < 300, "проверка имен не ограничена");
    }
    assert!(passed >= 100, "{passed}");
    // Проверка имен и завершение входа делят один запас, он возвращается за секунды
    tokio::time::sleep(std::time::Duration::from_millis(1_200)).await;
    srv.login("anna", PASSWORD).await.unwrap();
}

#[tokio::test]
async fn one_user_cannot_hold_endless_sockets() {
    let srv = start().await;
    srv.register("anna").await;
    let mut sockets = Vec::new();
    for _ in 0..32 {
        sockets.push(srv.ws_as("anna").await);
    }
    let cookie = format!("Cookie: {}\r\n", srv.cookie_of("anna"));
    let mut status = String::new();
    for _ in 0..20 {
        let (line, mut extra) = srv.ws(&cookie).await;
        status = line;
        if status.contains("429") {
            break;
        }
        assert!(extra.drain().await.2, "лишний сокет остался открыт");
    }
    assert!(status.contains("429"), "{status}");
    drop(sockets);
}

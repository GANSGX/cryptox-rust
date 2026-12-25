//! Что видит тот, кто наблюдает за сервером: виды операций, время и исходы, но не людей.

#![allow(clippy::unwrap_used)]

mod common;

use axum::{Router, body::Bytes, extract::State, routing::post};
use common::{request, start, start_with};
use cryptox_proto::ClientWireOp;
use edge_gateway::telemetry;
use std::sync::{Arc, Mutex};

type Received = Arc<Mutex<Vec<u8>>>;

/// Вместо Loki и Tempo: запоминает все, что прислал сервер.
async fn collector() -> (String, Received, Received) {
    let (traces, logs) = (Received::default(), Received::default());
    let keep = |State(store): State<Received>, body: Bytes| async move {
        store.lock().unwrap().extend_from_slice(&body);
    };
    let app = Router::new()
        .route("/traces", post(keep).with_state(Arc::clone(&traces)))
        .route("/logs", post(keep).with_state(Arc::clone(&logs)));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    (address, traces, logs)
}

fn contains(haystack: &[u8], needle: &str) -> bool {
    haystack
        .windows(needle.len())
        .any(|part| part == needle.as_bytes())
}

/// Один тест на файл: журнал у процесса общий.
#[tokio::test(flavor = "multi_thread")]
async fn observers_see_operations_but_never_people() {
    let (address, traces, logs) = collector().await;
    let exporter = telemetry::start_export(|name| match name {
        "CRYPTOX_TRACES_URL" => Some(format!("{address}/traces")),
        "CRYPTOX_LOGS_URL" => Some(format!("{address}/logs")),
        _ => None,
    })
    .unwrap();

    let srv = start().await;
    let recovery_key = srv.register("zhanna").await;
    srv.register("arkadiy").await;
    srv.send("zhanna", "arkadiy", "секретная встреча").await;
    assert_eq!(srv.history("arkadiy", "zhanna").await.len(), 1);
    let wrong = srv.login("zhanna", "Wrong!b4d6f8h2").await;
    assert!(wrong.is_err());

    // Место на диске кончилось: это сбой сервера, а не ошибка человека
    let full = start_with(|options| options.min_free_bytes = u64::MAX / 4).await;
    assert!(full.try_register("zhanna", "zhanna@mail.ru").await.is_err());
    tracing::error!(target: "edge_gateway", "проверочная запись");

    let metrics = srv.admin("GET", "/metrics", "").await.text();
    for line in [
        r#"cryptox_operations_total{op="message_send",outcome="done"} 1"#,
        r#"cryptox_operations_total{op="login_start",outcome="done"} 1"#,
        r#"cryptox_operation_duration_seconds_count{op="message_send"} 1"#,
    ] {
        assert!(metrics.contains(line), "нет строки {line}\n{metrics}");
    }
    let refused = full.admin("GET", "/metrics", "").await.text();
    let failed = r#"cryptox_operations_total{op="register_start",outcome="failed"} 1"#;
    assert!(refused.contains(failed), "{refused}");
    // Чужой запрос без сеанса ничего не измеряет: иначе цифры накрутил бы кто угодно
    let mut stranger = request(ClientWireOp::GetState, "nobody");
    stranger.caller_username = String::new();
    assert_eq!(srv.proto_with("", &stranger).await.status(), 401);
    let metrics = srv.admin("GET", "/metrics", "").await.text();
    assert!(!metrics.contains(r#"op="get_state",outcome="refused"} 1"#));

    tokio::task::spawn_blocking(move || drop(exporter))
        .await
        .unwrap();
    let (traces, logs) = (traces.lock().unwrap(), logs.lock().unwrap());
    for step in [
        "operation",
        "message_send",
        "work",
        "disk_write",
        "key_log_write",
        "failed",
    ] {
        assert!(contains(&traces, step), "в пути запроса нет шага {step}");
    }
    assert!(contains(&logs, "проверочная запись"));
    let cookie = srv.cookie_of("zhanna");
    let session = cookie.split('=').nth(1).unwrap();
    for secret in [
        "zhanna",
        "ZHANNA",
        "arkadiy",
        "mail.ru",
        "секретная",
        recovery_key.as_str(),
        session,
        "127.0.0.1",
    ] {
        for (name, sent) in [("следы", &traces), ("журнал", &logs)] {
            assert!(!contains(sent, secret), "{name} выдают {secret}");
        }
    }
}

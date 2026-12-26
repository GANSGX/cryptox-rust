//! Наблюдение целиком: живой мессенджер, который ломается, и оба адреса.

#![allow(clippy::unwrap_used)]

mod common;

use common::{Stand, start};
use serde_json::Value;
use watch_svc::{MINUTE_MS, now_ms};

fn state_of(status: &Value, id: &str) -> String {
    let services = status["services"].as_array().unwrap();
    let service = services.iter().find(|s| s["id"] == id).unwrap();
    service["state"].as_str().unwrap_or("unknown").to_string()
}

#[tokio::test(flavor = "multi_thread")]
async fn an_outage_is_seen_told_and_remembered() {
    let stand = start().await;
    let status = stand.public("/api/status").await.json();
    assert_eq!(state_of(&status, "app"), "unknown", "еще не проверяли");
    assert_eq!(status["services"][0]["uptime"], Value::Null);

    let start = now_ms() - 20 * MINUTE_MS;
    stand.messenger.operations("message_send", 100, 0);
    stand.check(start).await;
    stand.messenger.operations("message_send", 100, 40);
    stand.check(start + MINUTE_MS).await;
    // Про сам компьютер тоже может прийти сообщение: диск и память здесь настоящие
    let told = stand.telegram();
    let about_failures = |text: &&String| text.contains("Сообщения: сбоев 40 из 40 за 5 минут");
    assert_eq!(told.iter().filter(about_failures).count(), 1, "{told:?}");

    stand.messenger.stop();
    for step in 2..5 {
        stand.check(start + step * MINUTE_MS).await;
    }
    let now = now_ms();
    stand.check(now).await;
    let status = stand.public("/api/status").await.json();
    for id in ["app", "messages", "sign_in", "files"] {
        assert_eq!(state_of(&status, id), "down");
    }
    let incident = &status["incidents"][0];
    assert_eq!(incident["ended_ms"], Value::Null);
    assert_eq!(incident["updates"].as_array().unwrap().len(), 2);
    let overview = stand.admin("/api/overview").await.json();
    assert_eq!(overview["latest"]["problems"][0]["id"], "unreachable");
    assert!(stand.telegram().iter().any(|t| t.contains("не отвечает")));

    // Ожил: сбой закончен, но не сразу, а когда стало ясно, что это надолго
    stand.messenger.resume();
    // Старые сбои должны выйти из пятиминутного окна
    let mut later = now;
    for _ in 0..45 {
        later += MINUTE_MS / 4;
        stand.check(later).await;
    }
    let status = stand.public("/api/status").await.json();
    assert_eq!(state_of(&status, "app"), "works");
    let ended = status["incidents"][0]["ended_ms"].as_u64().unwrap();
    assert!((now..later - 5 * MINUTE_MS + 1).contains(&ended), "{ended}");
    let uptime = status["services"][0]["uptime"].as_f64().unwrap();
    assert!(uptime > 0.0 && uptime < 100.0, "{uptime}");
    assert!(stand.telegram().iter().any(|t| t.starts_with("✅ Прошло")));
}

#[tokio::test(flavor = "multi_thread")]
async fn the_public_address_does_not_show_the_insides() {
    let stand = start().await;
    stand.messenger.operations("message_send", 1, 0);
    stand.check(now_ms()).await;
    for path in ["/", "/status", "/healthz"] {
        assert_eq!(stand.public(path).await.status, 200, "{path}");
    }
    for path in [
        "/api/overview",
        "/api/journal",
        "/api/errors",
        "/api/chart/latency",
        "/api/traces",
        "/api/trace/ab",
    ] {
        assert_eq!(stand.public(path).await.status, 404, "{path}");
        assert_eq!(stand.admin(path).await.status, 200, "{path}");
    }
    let body = stand.public("/api/status").await.body;
    for inside in ["svc", "redb", "sqlite", "problems", "127.0.0.1", ".rs"] {
        assert!(!body.contains(inside), "{inside}: {body}");
    }
    let page = stand.public("/").await;
    assert!(page.head.contains("content-security-policy"));
    assert!(page.head.contains("x-frame-options: DENY"));
}

/// Чужая страница может направить имя своего сайта на этот компьютер.
#[tokio::test]
async fn the_dashboard_answers_only_to_its_own_names() {
    let stand = start().await;
    for path in ["/", "/api/overview", "/api/journal"] {
        let reply = stand.admin_as("evil.example:9091", path).await;
        assert_eq!(reply.status, 421, "{path}");
        assert!(!reply.body.contains("CryptoX") && !reply.body.contains('{'));
        assert!(reply.head.contains("nosniff"), "{}", reply.head);
        for own in ["localhost:9091", "watch.example"] {
            assert_eq!(stand.admin_as(own, path).await.status, 200, "{own}{path}");
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_dashboard_reads_all_stores() {
    let stand = start().await;
    let lines = stand.admin("/api/journal?hours=1&trace=ab").await.json();
    assert_eq!(lines[0]["text"], "ошибка записи на диск");
    assert_eq!(lines[0]["place"], "services/edge-gateway/src/a.rs:12");
    assert!(stand.asked("/loki/api/v1/query_range").contains("ab"));

    let errors = stand.admin("/api/errors").await.json();
    assert_eq!(
        (&errors[0]["count"], &errors[0]["is_new"]),
        (&2.into(), &true.into())
    );
    let action = errors[0]["advice"]["action"].as_str().unwrap();
    assert!(action.contains("место"), "{action}");

    let chart = stand.admin("/api/chart/operations?hours=1").await.json();
    assert_eq!(chart[0]["name"], "message_send");
    assert_eq!(chart[0]["points"].as_array().unwrap().len(), 241);
    assert_eq!(stand.admin("/api/chart/up").await.status, 400);

    let found = stand.admin("/api/traces?op=message_send&longer_ms=5").await;
    let found = found.json();
    assert_eq!(found[0]["trace_id"], "ab12", "сначала самые долгие");
    assert_eq!(
        (&found[0]["took_ms"], &found[0]["op"]),
        (&9.5.into(), &"message_send".into())
    );
    let steps = stand.admin("/api/trace/ab12").await.json();
    assert_eq!(
        (&steps[1]["name"], &steps[1]["depth"]),
        (&"work".into(), &1.into())
    );
    assert_eq!(steps[0]["outcome"], "done");

    // Новая ошибка журнала тоже попадает в Telegram, один раз
    stand.messenger.operations("message_send", 1, 0);
    stand.check(now_ms()).await;
    stand.check(now_ms()).await;
    let told = stand.telegram();
    let about_error = told.iter().filter(|t| t.contains("Новая ошибка")).count();
    assert_eq!(about_error, 1, "{told:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_missing_or_broken_store_is_explained() {
    let stand = Stand::without_stores().await;
    for path in [
        "/api/journal",
        "/api/errors",
        "/api/chart/online",
        "/api/traces",
    ] {
        let reply = stand.admin(path).await;
        assert_eq!(reply.status, 503, "{path}");
        assert!(reply.body.contains("just observe"), "{}", reply.body);
    }
    let overview = stand.admin("/api/overview").await.json();
    assert_eq!(overview["stores"]["journal"], false);
    assert_eq!(overview["is_fresh"], false, "проверок еще не было");
    assert_eq!(overview["checks"]["steps"][0]["title"], "сервер");

    let broken = start().await;
    broken.break_stores();
    let reply = broken.admin("/api/journal").await;
    assert_eq!(reply.status, 503);
    assert!(reply.body.contains("ответ 500"), "{}", reply.body);
}

#[tokio::test(flavor = "multi_thread")]
async fn checks_go_on_by_themselves() {
    let stand = start().await;
    stand.run();
    let started = std::time::Instant::now();
    loop {
        let status = stand.public("/api/status").await.json();
        if state_of(&status, "app") == "works" {
            break;
        }
        assert!(started.elapsed().as_secs() < 20, "проверка не началась");
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    let overview = stand.admin("/api/overview").await.json();
    assert_eq!(overview["latest"]["numbers"]["online"], 3.0);
}

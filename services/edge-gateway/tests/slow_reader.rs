//! Клиент, который перестал читать, не держит память сервера.

#![allow(clippy::expect_used, clippy::unwrap_used)]

mod common;

use common::start;
use std::time::{Duration, Instant};

#[tokio::test]
async fn a_client_that_stops_reading_is_disconnected() {
    let srv = start().await;
    srv.register("anna").await;
    srv.register("boris").await;
    let stuck = srv.ws_as("anna").await;
    let mut healthy = srv.ws_as("boris").await;
    let is_online = |user: &str| srv.state.active_ws_connections.contains_key(user);
    assert!(is_online("anna"));

    // Событий мало, чтобы не переполнить очередь, но они не помещаются в буферы системы
    let heavy = "x".repeat(4 * 1024 * 1024);
    for _ in 0..8 {
        srv.state
            .events
            .publish_to(&["anna"], &heavy, "boris", "anna", 0);
    }
    let started = Instant::now();
    while is_online("anna") {
        // Обычная проверка живости сработала бы только через 50 секунд
        assert!(
            started.elapsed() < Duration::from_secs(25),
            "сокет, который не читает, все еще открыт"
        );
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    assert!(
        started.elapsed() > Duration::from_secs(5),
        "сокет закрылся не по времени: {:?}",
        started.elapsed()
    );

    srv.send("anna", "boris", "привет").await;
    let (events, _, is_closed) = healthy.drain().await;
    assert!(!is_closed && events.iter().any(|e| e.event_type == "new_message"));
    drop(stuck);
}

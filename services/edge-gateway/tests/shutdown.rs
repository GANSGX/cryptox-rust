//! Остановка сервера: соединения не держат его вечно, база сразу свободна.

#![allow(clippy::expect_used, clippy::unwrap_used)]

mod common;

use common::{options, services};
use edge_gateway::{router::serve, state::GatewayState};
use std::{
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::{
    io::AsyncWriteExt,
    net::{TcpListener, TcpStream},
    sync::oneshot,
};

/// Просит сервер остановиться и возвращает, сколько он останавливался.
async fn stop_time(half_request: Option<&[u8]>) -> Duration {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("test.redb");
    let state = GatewayState::new(services::new_gateway(), options(&db)).unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let (stop, stopped) = oneshot::channel::<()>();
    let served = Arc::clone(&state);
    let server = tokio::spawn(serve(listener, None, served, async {
        let _ = stopped.await;
    }));
    let mut client = TcpStream::connect(address).await.unwrap();
    if let Some(bytes) = half_request {
        client.write_all(bytes).await.unwrap();
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    let asked = Instant::now();
    stop.send(()).unwrap();
    let limit = Duration::from_secs(20);
    let finished = tokio::time::timeout(limit, server).await;
    finished.expect("сервер не остановился").unwrap().unwrap();
    let took = asked.elapsed();
    assert!(TcpStream::connect(address).await.is_err());

    let left = Arc::downgrade(&state);
    drop(state);
    drop(client);
    while left.strong_count() > 0 {
        assert!(asked.elapsed() < limit, "база осталась занятой");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert!(GatewayState::new(services::new_gateway(), options(&db)).is_ok());
    took
}

#[tokio::test]
async fn an_idle_server_stops_at_once_and_a_stuck_client_delays_it_only_briefly() {
    let stuck = b"POST /rpc/v1/client-wire HTTP/1.1\r\nHost: a\r\nContent-Length: 900\r\n\r\nx";
    let (idle, stuck) = tokio::join!(stop_time(None), stop_time(Some(stuck)));
    assert!(idle < Duration::from_secs(3), "{idle:?}");
    assert!(stuck < Duration::from_secs(15), "{stuck:?}");
}

//! Поток сообщений от сообщников не отключает человека от сервера.

#![allow(clippy::expect_used, clippy::unwrap_used)]

mod common;

use common::{device::clock, start};
use std::sync::Arc;

#[tokio::test(flavor = "multi_thread")]
async fn a_flood_of_events_becomes_one_resync_and_keeps_the_connection() {
    let srv = start().await;
    srv.register("anna").await;
    srv.register("boris").await;
    let mut anna = srv.ws_as("anna").await;
    anna.drain().await;
    // Тяжелые события не успевают уйти в сеть, пока очередь переполняется
    let heavy = "x".repeat(32 * 1024);
    for _ in 0..3_000 {
        srv.state
            .events
            .publish_to(&["anna"], &heavy, "boris", "anna", 0);
    }
    let mut resyncs = 0;
    for _ in 0..10 {
        let (events, _, is_closed) = anna.drain().await;
        assert!(!is_closed, "поток событий оборвал соединение");
        resyncs += events.iter().filter(|e| e.event_type == "resync").count();
        if resyncs > 0 {
            break;
        }
    }
    assert_eq!(resyncs, 1);
    // После этого события снова приходят как обычно
    srv.send("boris", "anna", "привет").await;
    let (events, _, _) = anna.drain().await;
    assert!(events.iter().any(|e| e.event_type == "new_message"));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_stranger_cannot_flood_until_the_person_answers() {
    let srv = Arc::new(start().await);
    for name in ["anna", "mallory", "vera"] {
        srv.register(name).await;
    }
    let chat = srv.ready_chat("mallory", "anna").await;
    let send = async |count: usize| {
        let mut sending = tokio::task::JoinSet::new();
        for _ in 0..count {
            let (srv, envelope) = (Arc::clone(&srv), chat.seal("x", Vec::new(), None, clock()));
            sending.spawn(async move { srv.send_envelope("mallory", "anna", envelope).await.ok });
        }
        let results = sending.join_all().await;
        results.into_iter().filter(|is_sent| *is_sent).count()
    };
    let sent = send(150).await;
    assert!((100..110).contains(&sent), "принято {sent}");
    // Остальным это не мешает, а ответ снимает ограничение
    srv.send("vera", "anna", "привет").await;
    srv.send("anna", "mallory", "слушаю").await;
    assert_eq!(send(50).await, 50);
}

#[tokio::test]
async fn edits_from_a_stranger_are_limited_like_messages() {
    let srv = start().await;
    srv.register("anna").await;
    srv.register("mallory").await;
    srv.send("mallory", "anna", "x").await;
    let mut accepted = 0;
    for _ in 0..130 {
        let last = srv.history("mallory", "anna").await.pop().unwrap();
        if !srv.edit("mallory", "anna", &last.envelope, "y").await {
            break;
        }
        accepted += 1;
    }
    assert!((90..125).contains(&accepted), "принято {accepted}");
}

/// Первые сообщения приходят вместе, пока ни одно еще не записано.
#[tokio::test]
async fn one_new_person_is_counted_once() {
    let srv = start().await;
    for name in ["anna", "mallory"] {
        srv.register(name).await;
    }
    let mallory = srv.state.account("mallory").unwrap();
    assert!(!mallory.may_write_to("anna", || false));
    let mut asked = 0;
    for _ in 0..100 {
        let allow = || {
            asked += 1;
            true
        };
        assert!(mallory.may_write_to("anna", allow));
    }
    assert_eq!(asked, 1);
    assert!(!mallory.may_write_to("vera", || false));
    srv.send("mallory", "anna", "привет").await;
    assert!(mallory.may_write_to("anna", || false));
}

#[tokio::test]
async fn one_account_cannot_write_to_everyone() {
    let srv = start().await;
    srv.register("mallory").await;
    let mut refused = None;
    for n in 0..65 {
        let name = format!("person_{n}");
        srv.register(&name).await;
        let chat = srv.ready_chat("mallory", &name).await;
        let envelope = chat.seal("реклама", Vec::new(), None, clock());
        let resp = srv.send_envelope("mallory", &name, envelope).await;
        if !resp.ok {
            refused = Some((n, resp.error_message));
            break;
        }
    }
    let (count, reason) = refused.unwrap();
    assert!((60..63).contains(&count), "{count}");
    assert!(reason.contains("новых чатов"), "{reason}");
    // Знакомому человеку писать можно
    srv.send("mallory", "person_0", "привет").await;
}

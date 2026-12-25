//! Отказ второстепенных сервисов не останавливает переписку.

#![allow(clippy::expect_used, clippy::unwrap_used)]

mod common;

use common::{
    device::PASSWORD,
    services::{chat_key, new_gateway, onboard, seal},
    start_with,
};
use cryptox_e2ee::open_message;
use cryptox_proto::{ChannelId, MessageId, SendMessageAckProto, TenantId};
use edge_gateway::GatewayError;
use messaging_svc::MessagingError;
use prost::Message;

const NOW: u64 = 1_790_000_000_000;

#[tokio::test]
async fn chats_work_over_http_while_three_services_are_down() {
    let srv = start_with(|options| options.diagnostics = true).await;
    srv.register("anna").await;
    srv.register("boris").await;
    srv.send("anna", "boris", "до аварии").await;
    let toggle = async |outage: bool| {
        for service in ["auth", "directory", "presence"] {
            let body = format!(r#"{{"service":"{service}","outage":{outage}}}"#);
            let reply = srv.admin("POST", "/api/chaos/toggle", &body).await;
            assert_eq!(reply.status(), 200);
        }
    };
    toggle(true).await;
    srv.send("anna", "boris", "во время аварии").await;
    let history = srv.history("boris", "anna").await;
    assert_eq!(history[1].text, "во время аварии");
    assert!(srv.login("anna", PASSWORD).await.is_err());
    let metrics = srv.admin("GET", "/metrics", "").await.text();
    let is_cut_off = r#"cryptox_circuit_breaker_state{service="auth_vault_svc"} 2"#;
    assert!(metrics.contains(is_cut_off), "{metrics}");
    let failed = r#"cryptox_operations_total{op="login_start",outcome="failed"} 1"#;
    assert!(
        metrics.contains(failed),
        "отказ сервиса это сбой: {metrics}"
    );
    assert_eq!(srv.admin("GET", "/readyz", "").await.status(), 200);
    toggle(false).await;
    srv.login("anna", PASSWORD).await.unwrap();

    let metrics = srv.admin("GET", "/metrics", "").await;
    assert!(
        metrics
            .text()
            .contains(r#"cryptox_circuit_breaker_state{service="auth_vault_svc"} 0"#)
    );
    assert!(metrics.text().contains("cryptox_accounts 2"));
}

#[test]
fn realtime_and_history_survive_three_failed_services() {
    let gw = new_gateway();
    let tenant = TenantId::new_v7();
    let anna = onboard(&gw, tenant, "anna", NOW);
    let boris = onboard(&gw, tenant, "boris", NOW);
    let key = chat_key(&anna, &boris, NOW);
    let token = anna.token.to_wire_bytes();
    let first = seal(&anna, &key, "начало", NOW);
    let channel = ChannelId::from_slice(&first.channel_id).unwrap();
    let mut realtime = gw
        .subscribe_channel_realtime(&boris.token, channel, NOW)
        .unwrap();

    gw.auth_service().set_simulated_outage(true);
    gw.directory_service().set_simulated_outage(true);
    gw.presence_service().set_simulated_outage(true);
    for n in 1..=10 {
        let text = format!("сообщение {n}");
        let now = NOW + n;
        let envelope = seal(&anna, &key, &text, now);
        let ack = gw
            .handle_send_message_wire(&token, &envelope.to_wire_bytes(), now)
            .unwrap();
        let ack = SendMessageAckProto::decode(ack.as_slice()).unwrap();
        assert!(!ack.was_deduplicated);
        let pushed = realtime.try_recv().unwrap();
        let read = open_message(&key, &pushed).unwrap();
        assert_eq!(read, text.as_bytes());
    }
    assert_eq!(gw.absorbed_sidecar_failures(), 10);

    let (mut cursor, mut sizes) = (None, Vec::new());
    loop {
        let page = gw
            .handle_fetch_history(&boris.token, channel, cursor, 4, NOW + 500)
            .unwrap();
        sizes.push(page.envelopes.len());
        if !page.has_more {
            break;
        }
        cursor = Some(MessageId::from_slice(&page.next_before_cursor).unwrap());
    }
    assert_eq!(sizes, [4, 4, 2]);
}

#[test]
fn repeated_packets_are_stored_once_and_senders_cannot_be_spoofed() {
    let gw = new_gateway();
    let tenant = TenantId::new_v7();
    let anna = onboard(&gw, tenant, "anna", NOW);
    let boris = onboard(&gw, tenant, "boris", NOW);
    let mallory = onboard(&gw, tenant, "mallory", NOW);
    let key = chat_key(&anna, &boris, NOW);
    let envelope = seal(&anna, &key, "из лифта", NOW);
    let wire = envelope.to_wire_bytes();
    for attempt in 0..7 {
        let ack = gw
            .handle_send_message_wire(&anna.token.to_wire_bytes(), &wire, NOW + attempt)
            .unwrap();
        let ack = SendMessageAckProto::decode(ack.as_slice()).unwrap();
        assert_eq!(ack.was_deduplicated, attempt > 0);
    }
    let channel = ChannelId::from_slice(&envelope.channel_id).unwrap();
    let history = gw
        .handle_fetch_history(&anna.token, channel, None, 50, NOW + 100)
        .unwrap();
    assert_eq!(history.envelopes.len(), 1);
    let spoofed = gw.handle_send_message_wire(&mallory.token.to_wire_bytes(), &wire, NOW + 200);
    assert_eq!(
        spoofed.err(),
        Some(GatewayError::Messaging(
            MessagingError::SenderOrTenantSpoofing
        ))
    );
}

//! Подделка времени и лимит запросов на одного пользователя.

#![allow(clippy::expect_used, clippy::unwrap_used)]

mod common;

use common::services::{chat_key, new_gateway, onboard, seal};
use cryptox_e2ee::ChatKey;
use cryptox_proto::{ChannelId, MessageId, ProtoError, TenantId};
use edge_gateway::GatewayError;
use messaging_svc::MessagingError;
use presence_receipts_svc::PresenceError;

const NOW: u64 = 1_790_000_000_000;

#[test]
fn identifiers_from_the_far_future_are_rejected() {
    let gw = new_gateway();
    let tenant = TenantId::new_v7();
    let anna = onboard(&gw, tenant, "anna", NOW);
    let boris = onboard(&gw, tenant, "boris", NOW);
    let key = chat_key(&anna, &boris, NOW);
    // Такое сообщение навсегда осталось бы последним, а отметка прочтения закрыла бы весь чат
    let far = NOW + 80 * 365 * 24 * 3_600_000;
    let envelope = seal(&anna, &key, "привет из 2099", far);
    let id = MessageId::from_slice(&envelope.message_id).unwrap();
    let channel = ChannelId::from_slice(&envelope.channel_id).unwrap();

    let receipt = gw
        .presence_service()
        .record_read_receipt(&anna.token, channel, id, NOW);
    assert!(matches!(
        receipt.err(),
        Some(PresenceError::Proto(ProtoError::InvalidUuidV7OrTimestamp(
            _
        )))
    ));
    let sent = gw
        .messaging_service()
        .route_and_persist_envelope(&anna.token, envelope, NOW);
    assert!(matches!(
        sent.err(),
        Some(MessagingError::Proto(ProtoError::InvalidUuidV7OrTimestamp(
            _
        )))
    ));
}

#[test]
fn spam_of_one_user_does_not_affect_others() {
    let gw = new_gateway();
    let tenant = TenantId::new_v7();
    let anna = onboard(&gw, tenant, "anna", NOW);
    let boris = onboard(&gw, tenant, "boris", NOW);
    let from_anna = chat_key(&anna, &boris, NOW);
    let from_boris = chat_key(&boris, &anna, NOW);
    gw.configure_rate_limit(5, 1_000);
    let send = |from: &common::services::Member, key: &ChatKey, text: &str| {
        let envelope = seal(from, key, text, NOW);
        let token = from.token.to_wire_bytes();
        gw.handle_send_message_wire(&token, &envelope.to_wire_bytes(), NOW)
    };
    for n in 1..=8 {
        let result = send(&anna, &from_anna, &format!("спам {n}"));
        if n <= 5 {
            assert!(result.is_ok(), "запрос {n} в пределах квоты");
        } else {
            assert_eq!(result.err(), Some(GatewayError::RateLimitExceeded));
        }
    }
    assert!(send(&boris, &from_boris, "мне это не мешает").is_ok());
}

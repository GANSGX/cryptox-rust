//! Отправка сообщения.

use super::{
    OpResult,
    chat::Chat,
    media::{can_attach_media, finalize_uploads},
    ok_response,
    payload::build_rich_payload_from_request,
};
use crate::state::GatewayState;
use cryptox_core::XChaCha20Poly1305Provider;
use cryptox_proto::{ClientWireRequestProto, ClientWireResponseProto};

/// По стольким последним сообщениям восстанавливается счетчик шагов после перезапуска.
const RECENT_FOR_STEP: usize = 10;

pub fn send_message(state: &GatewayState, req: &ClientWireRequestProto) -> OpResult {
    let chat = Chat::open(state, req)?;
    let payload = build_rich_payload_from_request(req)?;
    if !can_attach_media(state, req, &chat.caller.username) {
        return Err("Вложение не найдено среди ваших загрузок".to_string());
    }

    let last_step = state
        .fetch_history(&chat.caller, chat.channel_id, None, RECENT_FOR_STEP)?
        .envelopes
        .iter()
        .map(|env| env.ratchet_step)
        .max()
        .unwrap_or(0);
    let envelope = chat
        .with_session_mut(|session| {
            session.ensure_outbound_step_above(last_step);
            session.encrypt_message(
                &chat.caller.identity,
                &XChaCha20Poly1305Provider,
                &payload.encode_prefixed(),
            )
        })?
        .map_err(|e| {
            tracing::error!(error = %e, "сообщение не зашифровано");
            "Ошибка шифрования сообщения".to_string()
        })?;

    let wire_len = state.deliver_message(&chat.caller, &envelope)?;
    finalize_uploads(state, req);
    remember_first_message(state, &chat);
    state.events.publish_chat(
        "new_message",
        &chat.caller.username,
        &chat.peer.username,
        wire_len,
    );
    Ok(ClientWireResponseProto {
        wire_bytes_len: wire_len,
        ratchet_step: envelope.ratchet_step,
        ..ok_response()
    })
}

/// Сообщение уже доставлено, поэтому сбой здесь не отменяет отправку: список чатов дополнится
/// при следующем сообщении.
fn remember_first_message(state: &GatewayState, chat: &Chat) {
    let (me, peer) = (&chat.caller.username, &chat.peer.username);
    let known = |owner: &str, other: &str| {
        state
            .persisted_accounts
            .get(owner)
            .is_some_and(|acc| acc.chat_partners.iter().any(|p| p == other))
    };
    if known(me, peer) && known(peer, me) {
        return;
    }
    if let Err(e) = state
        .remember_chat(me, peer)
        .and_then(|()| state.save_chat_sessions(&chat.caller))
    {
        tracing::error!(error = %e, "чат не добавлен в список");
    }
}

//! Прием сообщения. Текст зашифрован, сервер проверяет только автора, время и вложения.

use super::{OpResult, chat::Chat, media, ok_response};
use crate::state::{GatewayState, read_failed};
use cryptox_e2ee::verify_message_signature;
use cryptox_proto::{ClientWireRequestProto, EncryptedEnvelope, MessageId};

const MAX_CIPHERTEXT_BYTES: usize = 64 * 1024;
/// Приложение ставит время по часам сервера, запас нужен на медленную сеть.
const MAX_CLOCK_SKEW_MS: u64 = 2 * 60 * 1000;

/// Проверяет, что сообщение написал вызывающий и для этого чата.
pub fn authored_envelope<'a>(
    state: &GatewayState,
    chat: &Chat,
    req: &'a ClientWireRequestProto,
) -> Result<&'a EncryptedEnvelope, String> {
    let bad = || "Сообщение отклонено сервером".to_string();
    let envelope = req.envelope.as_ref().ok_or_else(bad)?;
    let is_valid = envelope.validate_structure().is_ok()
        && envelope.ciphertext.len() <= MAX_CIPHERTEXT_BYTES
        && envelope.channel_id == chat.channel_id.as_bytes()
        && verify_message_signature(&chat.caller.keys, envelope).is_ok();
    if !is_valid {
        return Err(bad());
    }
    state
        .storage
        .get_chat_key(state.tenant_id, chat.channel_id, envelope.key_epoch)
        .map_err(|e| read_failed(&e))?
        .ok_or_else(bad)?;
    Ok(envelope)
}

pub fn send_message(state: &GatewayState, req: &ClientWireRequestProto) -> OpResult {
    let chat = Chat::open(state, req)?;
    let envelope = authored_envelope(state, &chat, req)?;
    let id = MessageId::from_slice(&envelope.message_id).map_err(|e| e.to_string())?;
    // Время входит в номер сообщения: задним числом написать нельзя
    if id.timestamp_ms().abs_diff(GatewayState::now_ms()) > MAX_CLOCK_SKEW_MS
        || envelope.revision != 0
    {
        return Err("Время на устройстве не совпадает с сервером, обновите страницу".to_string());
    }
    media::check_attachable(state, chat.channel_id, envelope, &chat.caller.username)?;

    let wire_len = state.deliver_message(&chat.caller, chat.channel_id, envelope)?;
    media::finalize_uploads(state, envelope);
    // Сообщение уже доставлено, поэтому сбой здесь не отменяет отправку: список чатов
    // дополнится при следующем сообщении
    if let Err(e) = state.remember_chat(&chat.caller, &chat.peer) {
        tracing::error!(error = %e, "чат не добавлен в список");
    }
    chat.notify(state, "new_message", wire_len);
    Ok(ok_response())
}

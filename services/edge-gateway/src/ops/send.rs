//! Прием сообщения. Текст зашифрован, сервер проверяет только автора, время и вложения.

use super::{OpResult, chat::Chat, keys_outdated, media, ok_response};
use crate::state::{GatewayState, read_failed};
use cryptox_e2ee::verify_message_signature;
use cryptox_proto::{ClientWireRequestProto, EncryptedEnvelope, MessageId};

const MAX_CIPHERTEXT_BYTES: usize = 64 * 1024;
/// Приложение ставит время по часам сервера, запас нужен на медленную сеть.
const MAX_CLOCK_SKEW_MS: u64 = 2 * 60 * 1000;

/// Проверяет, что сообщение написал вызывающий и для этого чата. `None`: оно зашифровано
/// ключом чата, который выдан на прежние ключи участников.
pub fn authored_envelope<'a>(
    state: &GatewayState,
    chat: &Chat,
    req: &'a ClientWireRequestProto,
) -> Result<Option<&'a EncryptedEnvelope>, String> {
    let bad = || "Сообщение отклонено сервером".to_string();
    let envelope = req.envelope.as_ref().ok_or_else(bad)?;
    let is_valid = envelope.validate_structure().is_ok()
        && envelope.ciphertext.len() <= MAX_CIPHERTEXT_BYTES
        && envelope.channel_id == chat.channel_id.as_bytes();
    if !is_valid {
        return Err(bad());
    }
    let key = state
        .storage
        .get_chat_key(state.tenant_id, chat.channel_id, envelope.key_epoch)
        .map_err(|e| read_failed(&e))?
        .ok_or_else(bad)?;
    if !chat.is_current_key(&key) {
        return Ok(None);
    }
    verify_message_signature(chat.caller.keys().current(), envelope).map_err(|_| bad())?;
    Ok(Some(envelope))
}

pub fn send_message(state: &GatewayState, req: &ClientWireRequestProto) -> OpResult {
    let chat = Chat::open(state, req)?;
    let Some(envelope) = authored_envelope(state, &chat, req)? else {
        return Ok(keys_outdated());
    };
    let id = MessageId::from_slice(&envelope.message_id).map_err(|e| e.to_string())?;
    // Время входит в номер сообщения: задним числом написать нельзя
    if id.timestamp_ms().abs_diff(GatewayState::now_ms()) > MAX_CLOCK_SKEW_MS
        || envelope.revision != 0
    {
        return Err("Время на устройстве не совпадает с сервером, обновите страницу".to_string());
    }
    state.check_message_space(chat.caller.user_id)?;
    chat.check_stranger(state)?;
    media::check_attachable(state, chat.channel_id, envelope, chat.caller.user_id)?;

    let wire_len = state.deliver_message(&chat.caller, chat.channel_id, envelope)?;
    media::note_attached(state, envelope, chat.caller.user_id);
    // Сообщение уже доставлено, поэтому сбой здесь не отменяет отправку: список чатов
    // дополнится при следующем сообщении
    if let Err(e) = state.remember_chat(&chat.caller, &chat.peer) {
        tracing::error!(error = %e, "чат не добавлен в список");
    }
    chat.notify(state, "new_message", wire_len);
    Ok(ok_response())
}

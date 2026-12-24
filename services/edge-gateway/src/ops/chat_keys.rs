//! Ключи чатов. Сервер проверяет, кому они выданы, но открыть их не может.

use super::{OpResult, chat::Chat, keys_outdated, ok_response};
use crate::state::{GatewayState, read_failed, save_failed};
use cryptox_e2ee::verify_chat_key_record;
use cryptox_proto::{ChatKeyProto, ClientWireRequestProto, ClientWireResponseProto};

const MAX_KEYS_PER_PAGE: usize = 60;
const MAX_CLOCK_SKEW_MS: u64 = 5 * 60 * 1000;
/// Чаще ключ чата не меняется, кто бы из двоих его ни создавал: иначе вдвоем они засорили бы
/// диск тысячами ключей. Исключение: сменились ключи самого участника.
const MIN_ROTATION_INTERVAL_MS: u64 = 60 * 60 * 1000;

fn chat_response(chat: &Chat, chat_keys: Vec<ChatKeyProto>) -> ClientWireResponseProto {
    ClientWireResponseProto {
        username: chat.peer.username.clone(),
        display_name: chat.peer.display_name.clone(),
        public_keys: Some(chat.peer.keys().to_proto()),
        chat_keys,
        ..ok_response()
    }
}

/// Ключи собеседника и ключи чата с номерами больше `after_epoch`.
pub fn fetch(state: &GatewayState, req: &ClientWireRequestProto) -> OpResult {
    let chat = Chat::open(state, req)?;
    let (keys, has_more) = state
        .storage
        .fetch_chat_keys(
            state.tenant_id,
            chat.channel_id,
            req.after_epoch,
            MAX_KEYS_PER_PAGE,
        )
        .map_err(|e| read_failed(&e))?;
    Ok(ClientWireResponseProto {
        has_more,
        ..chat_response(&chat, keys)
    })
}

/// Принимает следующий ключ чата. В ответе ключ, который действует под этим номером:
/// собеседник мог успеть раньше.
pub fn publish(state: &GatewayState, req: &ClientWireRequestProto) -> OpResult {
    let bad = || "Ключ чата отклонен, обновите страницу".to_string();
    let chat = Chat::open(state, req)?;
    let record = req.chat_key.as_ref().ok_or_else(bad)?;
    let now_ms = GatewayState::now_ms();
    if !chat.is_current_key(record) {
        return Ok(keys_outdated());
    }
    if record.creator_user_id != chat.caller.user_id.as_bytes()
        || record.created_at_ms.abs_diff(now_ms) > MAX_CLOCK_SKEW_MS
        || verify_chat_key_record(
            chat.caller.keys().current(),
            chat.peer.keys().current(),
            record,
        )
        .is_err()
    {
        return Err(bad());
    }
    state.check_message_space(chat.caller.user_id)?;
    let last_epoch = record.epoch.saturating_sub(1);
    let previous = state
        .storage
        .get_chat_key(state.tenant_id, chat.channel_id, last_epoch)
        .map_err(|e| read_failed(&e))?;
    // Прежний ключ могли еще не записать параллельным запросом: без него возраст не проверить
    if last_epoch > 0 && previous.is_none() {
        return Err(bad());
    }
    let is_too_soon = previous.is_some_and(|last| {
        chat.is_current_key(&last)
            && now_ms.saturating_sub(last.created_at_ms) < MIN_ROTATION_INTERVAL_MS
    });
    if is_too_soon {
        return Err("Ключ чата недавно обновлялся".to_string());
    }
    let current = state
        .storage
        .append_chat_key(record)
        .map_err(|e| save_failed(&e))?;
    Ok(chat_response(&chat, vec![current]))
}

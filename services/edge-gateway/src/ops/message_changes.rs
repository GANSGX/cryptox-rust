//! Правка и удаление сообщений.

use super::{OpResult, chat::Chat, keys_outdated, ok_response, send::authored_envelope};
use crate::state::{GatewayState, save_failed};
use cryptox_proto::{ClientWireRequestProto, MessageId};

/// Заменяет сообщение следующей правкой. Автор, номер и вложения остаются прежними.
pub fn edit(state: &GatewayState, req: &ClientWireRequestProto) -> OpResult {
    let chat = Chat::open(state, req)?;
    let Some(edited) = authored_envelope(state, &chat, req)? else {
        return Ok(keys_outdated());
    };
    state.check_message_space(chat.caller.user_id)?;
    chat.check_stranger(state)?;
    let is_replaced = state
        .storage
        .replace_message(edited)
        .map_err(|e| save_failed(&e))?;
    if !is_replaced {
        return Err("Сообщение уже изменено или удалено, обновите чат".to_string());
    }
    let wire_len = u32::try_from(edited.to_wire_bytes().len()).unwrap_or(u32::MAX);
    chat.notify(state, "message_changed", wire_len);
    Ok(ok_response())
}

pub fn delete(state: &GatewayState, req: &ClientWireRequestProto) -> OpResult {
    let chat = Chat::open(state, req)?;
    let target = state.find_message(chat.channel_id, &req.target_message_id)?;

    let id = MessageId::from_slice(&target.message_id).map_err(|e| e.to_string())?;
    if !req.delete_for_everyone {
        state
            .storage
            .hide_message(state.tenant_id, chat.channel_id, id, chat.caller.user_id)
            .map_err(|e| save_failed(&e))?;
        // Остальные вкладки этого же пользователя тоже должны скрыть сообщение
        let me = chat.caller.username.as_str();
        state
            .events
            .publish_to(&[me], "message_changed", me, &chat.peer.username, 0);
        return Ok(ok_response());
    }

    let files = state
        .storage
        .delete_message(state.tenant_id, chat.channel_id, id)
        .map_err(|e| save_failed(&e))?;
    for media in files.iter().flatten() {
        state.media.removed(media, None);
    }
    chat.notify(state, "message_changed", 0);
    Ok(ok_response())
}

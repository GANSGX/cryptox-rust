//! Правка и удаление сообщений.

use super::{
    OpResult, chat::Chat, keys_outdated, media::wipe_media, ok_response, send::authored_envelope,
};
use crate::{
    hex::to_hex,
    state::{GatewayState, save_failed},
};
use cryptox_proto::{ClientWireRequestProto, MessageId};

/// Заменяет сообщение следующей правкой. Автор, номер и вложения остаются прежними.
pub fn edit(state: &GatewayState, req: &ClientWireRequestProto) -> OpResult {
    let chat = Chat::open(state, req)?;
    let Some(edited) = authored_envelope(state, &chat, req)? else {
        return Ok(keys_outdated());
    };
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

    if !req.delete_for_everyone {
        let id = to_hex(&target.message_id);
        state.update_account(&chat.caller, |record| {
            if !record.deleted_for_me_message_ids.contains(&id) {
                record.deleted_for_me_message_ids.push(id);
            }
        })?;
        // Остальные вкладки этого же пользователя тоже должны скрыть сообщение
        let me = chat.caller.username.as_str();
        state
            .events
            .publish_to(&[me], "message_changed", me, &chat.peer.username, 0);
        return Ok(ok_response());
    }

    let id = MessageId::from_slice(&target.message_id).map_err(|e| e.to_string())?;
    state
        .storage
        .delete_message_from_disk(state.tenant_id, chat.channel_id, id)
        .map_err(|e| save_failed(&e))?;
    for media_id in &target.media_ids {
        wipe_media(state, media_id);
    }
    chat.notify(state, "message_changed", 0);
    Ok(ok_response())
}

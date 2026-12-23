//! Правка и удаление сообщений.

use super::{OpResult, chat::Chat, media::wipe_payload_media, ok_response};
use crate::{hex::to_hex, state::GatewayState};
use cryptox_core::XChaCha20Poly1305Provider;
use cryptox_proto::{
    ClientWireRequestProto, ClientWireResponseProto, E2eeRichMessagePayloadProto, MessageId,
};

pub fn edit(state: &GatewayState, req: &ClientWireRequestProto) -> OpResult {
    let text = req.plaintext_message.trim();
    if text.is_empty() {
        return Err("Введите новый текст сообщения".to_string());
    }
    let chat = Chat::open(state, req)?;
    let target = state.find_message(&chat.caller, chat.channel_id, &req.target_message_id_short)?;
    if !chat.is_mine(&target) {
        return Err("Редактировать можно только собственные сообщения".to_string());
    }
    let message_id = MessageId::from_slice(&target.message_id).map_err(|e| e.to_string())?;
    // Без прежнего содержимого правка молча потеряла бы цитату и вложение
    let payload = E2eeRichMessagePayloadProto {
        text: text.to_string(),
        is_edited: true,
        ..chat.decrypt(&target)?
    };
    let updated = chat
        .with_session(|session| {
            session.encrypt_edited_message(
                &chat.caller.identity,
                &XChaCha20Poly1305Provider,
                message_id,
                target.ratchet_step,
                &payload.encode_prefixed(),
            )
        })?
        .map_err(|e| {
            tracing::error!(error = %e, "правка не зашифрована");
            "Ошибка шифрования сообщения".to_string()
        })?;

    let wire_len = u32::try_from(updated.to_wire_bytes().len()).unwrap_or(u32::MAX);
    state.replace_message(&chat.caller, updated)?;
    state.events.publish_chat(
        "message_changed",
        &chat.caller.username,
        &chat.peer.username,
        wire_len,
    );
    Ok(ClientWireResponseProto {
        wire_bytes_len: wire_len,
        ratchet_step: target.ratchet_step,
        ..ok_response()
    })
}

pub fn delete(state: &GatewayState, req: &ClientWireRequestProto) -> OpResult {
    let chat = Chat::open(state, req)?;
    let target = state.find_message(&chat.caller, chat.channel_id, &req.target_message_id_short)?;

    if !req.delete_for_everyone {
        let id = to_hex(&target.message_id);
        state.update_account(&chat.caller.username, |acc| {
            if !acc.deleted_for_me_message_ids.contains(&id) {
                acc.deleted_for_me_message_ids.push(id);
            }
        })?;
        // Остальные вкладки этого же пользователя тоже должны скрыть сообщение
        state.events.publish_to(
            &[&chat.caller.username],
            "message_changed",
            &chat.caller.username,
            &chat.peer.username,
            0,
        );
        return Ok(ok_response());
    }

    let payload = chat.decrypt(&target).ok();
    let message_id = MessageId::from_slice(&target.message_id).map_err(|e| e.to_string())?;
    state.erase_message(&chat.caller, chat.channel_id, message_id)?;
    if let Some(payload) = payload {
        wipe_payload_media(state, &payload);
    }
    state.events.publish_chat(
        "message_changed",
        &chat.caller.username,
        &chat.peer.username,
        0,
    );
    Ok(ok_response())
}

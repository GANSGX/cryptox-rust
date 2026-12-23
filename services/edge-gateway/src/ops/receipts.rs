//! Отметка чата прочитанным.

use super::{OpResult, chat::Chat, ok_response};
use crate::state::GatewayState;
use cryptox_proto::{ClientWireRequestProto, MessageId, ReadReceiptWatermarkProto};

pub fn mark_read(state: &GatewayState, req: &ClientWireRequestProto) -> OpResult {
    let chat = Chat::open(state, req)?;
    let reader = chat.caller.identity.user_id();
    let page = state.fetch_history(&chat.caller, chat.channel_id, None, 1)?;
    let Some(last) = page.envelopes.last() else {
        return Ok(ok_response());
    };
    let already_read = state
        .read_watermark(&chat.caller, chat.channel_id, reader)
        .is_some_and(|read| read >= last.message_id);
    if already_read {
        return Ok(ok_response());
    }

    let last_id = MessageId::from_slice(&last.message_id).map_err(|e| e.to_string())?;
    let now_ms = GatewayState::now_ms();
    if let Some(storage) = &state.disk_storage {
        storage
            .flush_watermarks_batch(&[ReadReceiptWatermarkProto {
                tenant_id: state.tenant_id.to_vec(),
                channel_id: chat.channel_id.to_vec(),
                user_id: reader.to_vec(),
                last_read_message_id: last_id.to_vec(),
                updated_at_ms: now_ms,
            }])
            .map_err(|e| {
                tracing::error!(error = %e, "отметка прочтения не сохранена");
                "Не удалось сохранить отметку прочтения".to_string()
            })?;
    }
    // Сервис статусов может быть недоступен: отметка уже на диске, чат от него не зависит
    let _ = state.gateway.presence_service().record_read_receipt(
        &chat.caller.active_token(),
        chat.channel_id,
        last_id,
        now_ms,
    );
    state.events.publish_chat(
        "read_receipt",
        &chat.caller.username,
        &chat.peer.username,
        0,
    );
    Ok(ok_response())
}

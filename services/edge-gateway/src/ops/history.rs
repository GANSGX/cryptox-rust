//! Страница истории чата.

use super::{OpResult, chat::Chat, ok_response};
use crate::{
    hex::{from_hex, to_hex},
    state::{GatewayState, MAX_HISTORY_PAGE},
};
use cryptox_proto::{ClientWireRequestProto, ClientWireResponseProto, MessageId};
use cryptox_storage::HistoryRange;

/// Курсор «строго до этого сообщения».
fn parse_cursor(raw: &str) -> Result<Option<MessageId>, String> {
    if raw.trim().is_empty() {
        return Ok(None);
    }
    from_hex::<16>(raw)
        .and_then(|id| MessageId::from_slice(&id).ok())
        .map(Some)
        .ok_or_else(|| "Некорректный курсор истории".to_string())
}

pub fn fetch(state: &GatewayState, req: &ClientWireRequestProto) -> OpResult {
    let chat = Chat::open(state, req)?;
    let range = HistoryRange {
        from_ms: req.date_from_ms,
        to_ms: req.date_to_ms,
        before: parse_cursor(&req.before_message_id)?,
    };
    let limit = match req.limit as usize {
        0 => MAX_HISTORY_PAGE,
        n => n,
    };
    let page = state.fetch_history(chat.channel_id, range, limit)?;
    let view = chat.view(state, &page.envelopes)?;
    Ok(ClientWireResponseProto {
        messages: page
            .envelopes
            .into_iter()
            .filter(|env| !view.is_hidden(env))
            .map(|env| view.item(env))
            .collect(),
        has_more: page.has_more,
        next_before_message_id: to_hex(&page.next_before_cursor),
        ..ok_response()
    })
}

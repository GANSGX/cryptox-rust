//! Страница истории чата.

use super::{OpResult, chat::Chat, ok_response};
use crate::{
    hex::{parse_id_prefix, to_hex},
    state::{GatewayState, MAX_HISTORY_PAGE},
};
use cryptox_proto::{ClientWireRequestProto, ClientWireResponseProto, MessageId};

/// Курсор «строго до этого сообщения».
pub fn parse_cursor(raw: &str) -> Result<Option<MessageId>, String> {
    if raw.trim().is_empty() {
        return Ok(None);
    }
    let bad = || "Некорректный курсор истории".to_string();
    let (lower, _) = parse_id_prefix(raw).ok_or_else(bad)?;
    MessageId::from_slice(&lower).map(Some).map_err(|_| bad())
}

pub fn fetch(state: &GatewayState, req: &ClientWireRequestProto) -> OpResult {
    let chat = Chat::open(state, req)?;
    let before = parse_cursor(&req.before_message_id_short)?;
    let limit = match req.limit as usize {
        0 => MAX_HISTORY_PAGE,
        n => n.min(MAX_HISTORY_PAGE),
    };

    let (envelopes, has_more) = if req.date_from_ms > 0 || req.date_to_ms > 0 {
        let (mut newest_first, has_more) = state.fetch_date_range(
            &chat.caller,
            chat.channel_id,
            (req.date_from_ms, req.date_to_ms),
            before,
            limit,
        )?;
        newest_first.reverse();
        (newest_first, has_more)
    } else {
        let page = state.fetch_history(&chat.caller, chat.channel_id, before, limit)?;
        (page.envelopes, page.has_more)
    };

    let view = chat.view(state);
    let next_before_message_id_short = envelopes
        .first()
        .filter(|_| has_more)
        .map(|env| to_hex(&env.message_id))
        .unwrap_or_default();
    Ok(ClientWireResponseProto {
        channel_id_hex: to_hex(chat.channel_id.as_bytes()),
        messages: envelopes
            .iter()
            .filter(|env| !view.is_hidden(env))
            .map(|env| view.feed_item(env))
            .collect(),
        has_more,
        next_before_message_id_short,
        ..ok_response()
    })
}

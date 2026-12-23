//! Поиск по тексту и именам файлов внутри чата.

use super::{OpResult, chat::Chat, history::parse_cursor, ok_response};
use crate::{hex::to_hex, state::GatewayState};
use cryptox_proto::{
    ClientWireRequestProto, ClientWireResponseProto, E2eeRichMessagePayloadProto, MessageId,
};

const DEFAULT_RESULTS: usize = 20;
const MAX_RESULTS: usize = 50;
const SCAN_BATCH: usize = 100;
/// За один запрос просматривается не больше сообщений, дальше клиент продолжает по курсору.
const MAX_SCANNED: usize = 5_000;

fn matches(payload: &E2eeRichMessagePayloadProto, query: &str) -> bool {
    query.is_empty()
        || payload.text.to_lowercase().contains(query)
        || payload.attachment_file_name.to_lowercase().contains(query)
}

pub fn search_messages(state: &GatewayState, req: &ClientWireRequestProto) -> OpResult {
    let chat = Chat::open(state, req)?;
    let view = chat.view(state);
    let query = req.search_query.trim().to_lowercase();
    let page_limit = match req.limit as usize {
        0 => DEFAULT_RESULTS,
        n => n.min(MAX_RESULTS),
    };

    let mut cursor = parse_cursor(&req.before_message_id_short)?;
    let mut messages = Vec::new();
    let mut scanned = 0;
    let has_more = 'scan: loop {
        let (batch, more) = state.fetch_date_range(
            &chat.caller,
            chat.channel_id,
            (req.date_from_ms, req.date_to_ms),
            cursor,
            SCAN_BATCH,
        )?;
        for env in &batch {
            let payload = if view.is_hidden(env) {
                None
            } else {
                chat.decrypt(env).ok().filter(|p| matches(p, &query))
            };
            if let Some(payload) = payload {
                if messages.len() == page_limit {
                    break 'scan true;
                }
                messages.push(view.item(env, payload));
            }
            cursor = MessageId::from_slice(&env.message_id).ok();
        }
        scanned += batch.len();
        if !more || batch.is_empty() {
            break false;
        }
        if scanned >= MAX_SCANNED {
            break true;
        }
    };

    Ok(ClientWireResponseProto {
        channel_id_hex: to_hex(chat.channel_id.as_bytes()),
        messages,
        has_more,
        next_before_message_id_short: cursor
            .filter(|_| has_more)
            .map(|id| to_hex(id.as_bytes()))
            .unwrap_or_default(),
        ..ok_response()
    })
}

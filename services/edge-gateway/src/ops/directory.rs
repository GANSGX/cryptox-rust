//! Профиль, список чатов и поиск людей.

use super::{OpResult, account_response, caller, chat::Chat, ok_response};
use crate::state::{Account, GatewayState, read_failed};
use cryptox_proto::{
    ClientDirectoryPeerProto, ClientWireRequestProto, ClientWireResponseProto, MessageId,
};
use cryptox_storage::HistoryRange;
use std::{cmp::Reverse, sync::Arc};

const MAX_SEARCH_RESULTS: usize = 50;
/// Больше непрочитанных клиент все равно показывает как «99+».
const MAX_COUNTED_UNREAD: usize = 100;

fn peer_card(state: &GatewayState, account: &Account) -> ClientDirectoryPeerProto {
    let (is_online, last_seen_ms) = state.get_peer_presence(account);
    ClientDirectoryPeerProto {
        username: account.username.clone(),
        display_name: account.display_name.clone(),
        is_online,
        last_seen_ms,
        ..ClientDirectoryPeerProto::default()
    }
}

/// Карточка чата: последнее видимое сообщение и число непрочитанных.
fn chat_card(
    state: &GatewayState,
    chat: &Chat,
    include_keys: bool,
) -> Result<ClientDirectoryPeerProto, String> {
    let read_up_to = state.read_watermark(&chat.caller, chat.channel_id, chat.caller.user_id);
    let is_unread = |id: &Vec<u8>| read_up_to.as_ref().is_none_or(|read| id > read);
    let latest = |limit| state.fetch_history(chat.channel_id, HistoryRange::default(), limit);

    let mut page = latest(1)?;
    let mut view = chat.view(state, &page.envelopes)?;
    let needs_more = page.envelopes.last().is_some_and(|newest| {
        view.is_hidden(newest) || !chat.is_mine(newest) && is_unread(&newest.message_id)
    });
    if needs_more {
        page = latest(MAX_COUNTED_UNREAD)?;
        view = chat.view(state, &page.envelopes)?;
        page.envelopes.retain(|env| !view.is_hidden(env));
    }
    let unread = page
        .envelopes
        .iter()
        .filter(|env| !chat.is_mine(env) && is_unread(&env.message_id))
        .count();
    let last = page.envelopes.pop();
    let last_message_key = match &last {
        Some(env) if include_keys => state
            .storage
            .get_chat_key(state.tenant_id, chat.channel_id, env.key_epoch)
            .map_err(|e| read_failed(&e))?,
        _ => None,
    };
    Ok(ClientDirectoryPeerProto {
        unread_count: u32::try_from(unread).unwrap_or(u32::MAX),
        last_message: last.map(|env| view.item(env)),
        last_message_key,
        public_keys: include_keys.then(|| chat.peer.keys().to_proto()),
        ..peer_card(state, &chat.peer)
    })
}

pub fn get_state(state: &GatewayState, req: &ClientWireRequestProto) -> OpResult {
    Ok(account_response(&*caller(state, req)?))
}

/// Пустой запрос возвращает чаты пользователя, непустой ищет людей по началу имени.
pub fn search(state: &GatewayState, req: &ClientWireRequestProto) -> OpResult {
    let me = caller(state, req)?;
    let query = req
        .search_query
        .trim()
        .trim_start_matches('@')
        .to_lowercase();
    let peers = if query.is_empty() {
        chat_list(state, &me, req.include_keys)
    } else {
        find_people(state, &me, &query)?
    };
    Ok(ClientWireResponseProto {
        peers,
        ..ok_response()
    })
}

fn sent_at(card: &ClientDirectoryPeerProto) -> u64 {
    card.last_message
        .as_ref()
        .and_then(|message| message.envelope.as_ref())
        .and_then(|env| MessageId::from_slice(&env.message_id).ok())
        .map_or(0, |id| id.timestamp_ms())
}

fn chat_list(
    state: &GatewayState,
    me: &Arc<Account>,
    include_keys: bool,
) -> Vec<ClientDirectoryPeerProto> {
    let mut chats: Vec<_> = me
        .chat_partners()
        .iter()
        .filter_map(|partner| {
            let peer = state.account(partner)?;
            let card = Chat::between(state, Arc::clone(me), Arc::clone(&peer))
                .and_then(|chat| chat_card(state, &chat, include_keys));
            Some(card.unwrap_or_else(|e| {
                tracing::warn!(error = %e, "сводка чата не построена");
                peer_card(state, &peer)
            }))
        })
        .collect();
    chats.sort_by_key(|card| Reverse(sent_at(card)));
    chats
}

fn find_people(
    state: &GatewayState,
    me: &Account,
    query: &str,
) -> Result<Vec<ClientDirectoryPeerProto>, String> {
    // Свои собеседники находятся и по имени, остальные только по @username
    let mut found: Vec<_> = me
        .chat_partners()
        .iter()
        // «Избранное» приложение находит само: сервер не знает, как оно называется
        .filter(|partner| **partner != me.username)
        .filter_map(|partner| state.account(partner))
        .filter(|a| a.username.contains(query) || a.display_name.to_lowercase().contains(query))
        .map(|account| peer_card(state, &account))
        .collect();

    let is_username = query
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'_');
    if is_username {
        let matches = state
            .gateway
            .handle_search_users(
                &me.active_token(),
                query,
                MAX_SEARCH_RESULTS,
                GatewayState::now_ms(),
            )
            .map_err(|e| e.to_string())?;
        for entry in matches.entries {
            if entry.username != me.username
                && !found.iter().any(|p| p.username == entry.username)
                && let Some(account) = state.account(&entry.username)
            {
                found.push(peer_card(state, &account));
            }
        }
    }
    found.truncate(MAX_SEARCH_RESULTS);
    Ok(found)
}

//! Профиль, список чатов и поиск людей.

use super::{OpResult, chat::Chat, ok_response};
use crate::state::{ClientDeviceEnclave, GatewayState};
use cryptox_proto::{
    ClientDecryptedMessageItemProto, ClientDirectoryPeerProto, ClientWireRequestProto,
    ClientWireResponseProto,
};
use std::sync::atomic::Ordering;

const MAX_SEARCH_RESULTS: usize = 50;
/// Больше непрочитанных клиент все равно показывает как «99+».
const MAX_COUNTED_UNREAD: usize = 100;

fn peer_card(state: &GatewayState, enclave: &ClientDeviceEnclave) -> ClientDirectoryPeerProto {
    let (is_online, last_seen_ms) = state.get_peer_presence(&enclave.username);
    ClientDirectoryPeerProto {
        username: enclave.username.clone(),
        display_name: enclave.display_name.clone(),
        key_version: 1,
        transparency_seq: 1,
        device_number: 1,
        vault_version: 1,
        is_online,
        last_seen_ms,
        ..ClientDirectoryPeerProto::default()
    }
}

/// Последнее видимое сообщение и число непрочитанных.
fn chat_summary(
    state: &GatewayState,
    caller: &str,
    peer: &str,
) -> Result<(Option<ClientDecryptedMessageItemProto>, u32), String> {
    let chat = Chat::between(state, caller, peer)?;
    let view = chat.view(state);
    let read_up_to = state.read_watermark(
        &chat.caller,
        chat.channel_id,
        chat.caller.identity.user_id(),
    );
    let is_unread = |id: &Vec<u8>| read_up_to.as_ref().is_none_or(|read| id > read);

    let page = state.fetch_history(&chat.caller, chat.channel_id, None, 1)?;
    let Some(newest) = page.envelopes.last() else {
        return Ok((None, 0));
    };
    let has_unread = !chat.is_mine(newest) && is_unread(&newest.message_id);
    if !has_unread && !view.is_hidden(newest) {
        return Ok((Some(view.feed_item(newest)), 0));
    }

    let page = state.fetch_history(&chat.caller, chat.channel_id, None, MAX_COUNTED_UNREAD)?;
    let visible: Vec<_> = page
        .envelopes
        .iter()
        .filter(|env| !view.is_hidden(env))
        .collect();
    let unread = visible
        .iter()
        .filter(|env| !chat.is_mine(env) && is_unread(&env.message_id))
        .count();
    Ok((
        visible.last().map(|env| view.feed_item(env)),
        u32::try_from(unread).unwrap_or(u32::MAX),
    ))
}

pub fn get_state(state: &GatewayState, req: &ClientWireRequestProto) -> OpResult {
    let me = state
        .enclave(&req.caller_username)
        .ok_or("Аккаунт не найден")?;
    Ok(ClientWireResponseProto {
        username: me.username.clone(),
        display_name: me.display_name.clone(),
        device_number: me.device_number,
        vault_version: me.vault_version.load(Ordering::Relaxed),
        ..ok_response()
    })
}

/// Пустой запрос возвращает чаты пользователя, непустой ищет людей по началу имени.
pub fn search(state: &GatewayState, req: &ClientWireRequestProto) -> OpResult {
    let query = req
        .search_query
        .trim()
        .trim_start_matches('@')
        .to_lowercase();
    let mut peers = if query.is_empty() {
        chat_list(state, &req.caller_username)
    } else {
        find_people(state, &req.caller_username, &query)?
    };
    peers.retain(|peer| peer.username != req.caller_username);
    Ok(ClientWireResponseProto {
        peers,
        ..ok_response()
    })
}

fn chat_list(state: &GatewayState, caller: &str) -> Vec<ClientDirectoryPeerProto> {
    let mut chats: Vec<ClientDirectoryPeerProto> = state
        .chat_partners(caller)
        .iter()
        .filter_map(|partner| {
            let enclave = state.enclave(partner)?;
            let (last_message, unread_count) =
                chat_summary(state, caller, partner).unwrap_or_else(|e| {
                    tracing::warn!(error = %e, "сводка чата не построена");
                    (None, 0)
                });
            Some(ClientDirectoryPeerProto {
                last_message,
                unread_count,
                ..peer_card(state, &enclave)
            })
        })
        .collect();
    chats.sort_by_key(|chat| {
        std::cmp::Reverse(chat.last_message.as_ref().map_or(0, |m| m.timestamp_ms))
    });
    chats
}

fn find_people(
    state: &GatewayState,
    caller: &str,
    query: &str,
) -> Result<Vec<ClientDirectoryPeerProto>, String> {
    let me = state.enclave(caller).ok_or("Аккаунт не найден")?;
    // Свои собеседники находятся и по имени, остальные только по @username
    let mut found: Vec<ClientDirectoryPeerProto> = state
        .chat_partners(caller)
        .iter()
        .filter_map(|partner| state.enclave(partner))
        .filter(|e| e.username.contains(query) || e.display_name.to_lowercase().contains(query))
        .map(|e| peer_card(state, &e))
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
            if !found.iter().any(|p| p.username == entry.username)
                && let Some(enclave) = state.enclave(&entry.username)
            {
                found.push(peer_card(state, &enclave));
            }
        }
    }
    found.truncate(MAX_SEARCH_RESULTS);
    Ok(found)
}

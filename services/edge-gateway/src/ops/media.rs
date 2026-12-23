//! Загрузка и выдача фрагментов голосовых и файлов. Их шифрует устройство, ключ лежит
//! внутри сообщения, поэтому сервер видит только размер.
//!
//! Пока сообщение не отправлено, дописывать и удалять фрагменты может только тот, кто начал
//! загрузку. После отправки файл неизменяем и удаляется только вместе с сообщением.

use super::{OpResult, caller, chat::Chat, ok_response};
use crate::{
    hex::parse_hex_16,
    state::{GatewayState, PendingUpload, read_failed, save_failed},
};
use cryptox_proto::{
    ChannelId, ClientWireRequestProto, ClientWireResponseProto, EncryptedEnvelope,
};
use dashmap::mapref::entry::Entry;

/// Фрагмент в 128 КБ и служебные данные шифра.
const MAX_CHUNK_BYTES: usize = 131_072 + 64;
const MAX_CHUNKS_PER_MEDIA: u32 = 32_768;
const MAX_PENDING_PER_USER: usize = 32;
const STALE_UPLOAD_MS: u64 = 24 * 60 * 60 * 1000;
const DEFAULT_FETCH_BATCH: usize = 16;
const MAX_FETCH_BATCH: usize = 32;

fn requested_media(req: &ClientWireRequestProto) -> Result<[u8; 16], String> {
    parse_hex_16(&req.media_id)
        .ok_or_else(|| "Некорректный идентификатор файла (ожидается 32 hex)".to_string())
}

fn media_exists(state: &GatewayState, media_id: [u8; 16]) -> bool {
    // Ошибка чтения трактуется как «занято», чтобы не перезаписать чужие данные
    state
        .storage
        .fetch_voice_chunks_range(state.tenant_id, media_id, 0, 1)
        .map_or(true, |(chunks, _)| !chunks.is_empty())
}

fn claim_upload(state: &GatewayState, media_id: [u8; 16], username: &str) -> Result<(), String> {
    let taken = || Err("Этот идентификатор медиа уже занят".to_string());
    if let Some(upload) = state.pending_uploads.get(&media_id) {
        return if upload.owner == username {
            Ok(())
        } else {
            taken()
        };
    }
    let own = state
        .pending_uploads
        .iter()
        .filter(|upload| upload.owner == username)
        .count();
    if own >= MAX_PENDING_PER_USER {
        return Err("Слишком много незавершенных загрузок".to_string());
    }
    match state.pending_uploads.entry(media_id) {
        Entry::Occupied(upload) if upload.get().owner == username => Ok(()),
        Entry::Vacant(slot) if !media_exists(state, media_id) => {
            slot.insert(PendingUpload {
                owner: username.to_string(),
                started_ms: GatewayState::now_ms(),
            });
            Ok(())
        }
        _ => taken(),
    }
}

fn owns_upload(state: &GatewayState, media_id: &[u8], username: &str) -> bool {
    <[u8; 16]>::try_from(media_id).is_ok_and(|id| {
        state
            .pending_uploads
            .get(&id)
            .is_some_and(|upload| upload.owner == username)
    })
}

/// К сообщению можно приложить только собственную загрузку: иначе, удалив такое сообщение,
/// отправитель стер бы чужой файл.
pub fn check_attachable(
    state: &GatewayState,
    channel_id: ChannelId,
    envelope: &EncryptedEnvelope,
    username: &str,
) -> Result<(), String> {
    let is_own = envelope
        .media_ids
        .iter()
        .all(|id| owns_upload(state, id, username));
    // При повторной отправке после обрыва связи загрузка уже закреплена за этим сообщением
    let is_repeat = || {
        state
            .find_message(channel_id, &crate::hex::to_hex(&envelope.message_id))
            .is_ok_and(|saved| saved == *envelope)
    };
    if is_own || is_repeat() {
        Ok(())
    } else {
        Err("Вложение не найдено среди ваших загрузок".to_string())
    }
}

/// Закрепляет файлы за отправленным сообщением.
pub fn finalize_uploads(state: &GatewayState, envelope: &EncryptedEnvelope) {
    for id in &envelope.media_ids {
        if let Ok(id) = <[u8; 16]>::try_from(id.as_slice()) {
            state.pending_uploads.remove(&id);
        }
    }
}

pub fn upload_chunk(state: &GatewayState, req: &ClientWireRequestProto) -> OpResult {
    let media_id = requested_media(req)?;
    if req.chunk_data.is_empty() || req.chunk_data.len() > MAX_CHUNK_BYTES {
        return Err("Некорректный размер фрагмента файла".to_string());
    }
    if req.chunk_index >= MAX_CHUNKS_PER_MEDIA {
        return Err("Файл слишком большой".to_string());
    }
    claim_upload(state, media_id, &caller(state, req)?.username)?;
    state
        .storage
        .put_voice_chunk(state.tenant_id, media_id, req.chunk_index, &req.chunk_data)
        .map_err(|e| save_failed(&e))?;
    Ok(ok_response())
}

/// Отдает фрагменты файла, приложенного к сообщению этого чата.
pub fn fetch_chunks(state: &GatewayState, req: &ClientWireRequestProto) -> OpResult {
    let media_id = requested_media(req)?;
    let chat = Chat::open(state, req)?;
    let message = state.find_message(chat.channel_id, &req.target_message_id)?;
    if !message.media_ids.iter().any(|id| *id == media_id) {
        return Err("Файл недоступен в этом чате".to_string());
    }
    let limit = match req.limit as usize {
        0 => DEFAULT_FETCH_BATCH,
        n => n.min(MAX_FETCH_BATCH),
    };
    let (media_chunks, has_more) = state
        .storage
        .fetch_voice_chunks_range(state.tenant_id, media_id, req.chunk_index, limit)
        .map_err(|e| read_failed(&e))?;
    Ok(ClientWireResponseProto {
        media_chunks,
        has_more,
        ..ok_response()
    })
}

pub fn discard_upload(state: &GatewayState, req: &ClientWireRequestProto) -> OpResult {
    let media_id = requested_media(req)?;
    if !owns_upload(state, &media_id, &req.caller_username) {
        return Err("Отменить можно только собственную незавершенную загрузку".to_string());
    }
    wipe_media(state, &media_id);
    state.pending_uploads.remove(&media_id);
    Ok(ok_response())
}

pub fn wipe_media(state: &GatewayState, media_id: &[u8]) {
    let Ok(id) = <[u8; 16]>::try_from(media_id) else {
        return;
    };
    if let Err(e) = state.storage.delete_voice_media(state.tenant_id, id) {
        tracing::error!(error = %e, "файл не удален с диска");
    }
}

/// Удаляет загрузки, которые так и не стали сообщением.
pub fn purge_stale_uploads(state: &GatewayState) {
    let now_ms = GatewayState::now_ms();
    let stale: Vec<[u8; 16]> = state
        .pending_uploads
        .iter()
        .filter(|upload| now_ms.saturating_sub(upload.started_ms) >= STALE_UPLOAD_MS)
        .map(|upload| *upload.key())
        .collect();
    for id in stale {
        wipe_media(state, &id);
        state.pending_uploads.remove(&id);
    }
}

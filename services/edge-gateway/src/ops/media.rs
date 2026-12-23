//! Загрузка и выдача зашифрованных фрагментов голосовых и вложений.
//!
//! Пока сообщение не отправлено, дописывать и удалять фрагменты может только тот, кто начал
//! загрузку. После отправки медиа неизменяемо и удаляется только вместе с сообщением.

use super::{OpResult, chat::Chat, ok_response};
use crate::{
    hex::parse_hex_16,
    state::{GatewayState, PendingUpload},
};
use cryptox_core::XChaCha20Poly1305Provider;
use cryptox_proto::{ClientWireRequestProto, ClientWireResponseProto, E2eeRichMessagePayloadProto};
use dashmap::mapref::entry::Entry;

const MAX_CHUNK_BYTES: usize = 131_072;
const MAX_CHUNKS_PER_MEDIA: u32 = 32_768;
const MAX_PENDING_PER_USER: usize = 32;
const STALE_UPLOAD_MS: u64 = 24 * 60 * 60 * 1000;
const DEFAULT_FETCH_BATCH: usize = 16;
const MAX_FETCH_BATCH: usize = 32;

fn requested_media(req: &ClientWireRequestProto) -> Result<([u8; 16], String), String> {
    let raw = if req.voice_media_id.trim().is_empty() {
        &req.attachment_media_id
    } else {
        &req.voice_media_id
    };
    parse_hex_16(raw)
        .map(|id| (id, raw.trim().to_ascii_lowercase()))
        .ok_or_else(|| "Некорректный идентификатор медиа (ожидается 32 hex)".to_string())
}

fn media_exists(state: &GatewayState, media_id: [u8; 16]) -> bool {
    match &state.disk_storage {
        // Ошибка чтения трактуется как «занято», чтобы не перезаписать чужие данные
        Some(storage) => storage
            .fetch_voice_chunks_range(state.tenant_id, media_id, 0, 1)
            .map_or(true, |(chunks, _)| !chunks.is_empty()),
        None => state.ram_voice_chunks.contains_key(&(media_id, 0)),
    }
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

fn owns_upload(state: &GatewayState, media_id: [u8; 16], username: &str) -> bool {
    state
        .pending_uploads
        .get(&media_id)
        .is_some_and(|upload| upload.owner == username)
}

/// К сообщению можно приложить только собственную загрузку: иначе, удалив такое сообщение,
/// отправитель стер бы чужой файл.
pub fn can_attach_media(
    state: &GatewayState,
    req: &ClientWireRequestProto,
    username: &str,
) -> bool {
    [&req.voice_media_id, &req.attachment_media_id]
        .into_iter()
        .filter(|raw| !raw.trim().is_empty())
        .all(|raw| parse_hex_16(raw).is_some_and(|id| owns_upload(state, id, username)))
}

/// Фиксирует медиа после успешной отправки сообщения.
pub fn finalize_uploads(state: &GatewayState, req: &ClientWireRequestProto) {
    for raw in [&req.voice_media_id, &req.attachment_media_id] {
        if let Some(id) = parse_hex_16(raw) {
            state.pending_uploads.remove(&id);
        }
    }
}

pub fn upload_chunk(state: &GatewayState, req: &ClientWireRequestProto) -> OpResult {
    let (media_id, voice_media_id) = requested_media(req)?;
    if req.voice_chunk_data.is_empty() || req.voice_chunk_data.len() > MAX_CHUNK_BYTES {
        return Err("Некорректный размер медиа-чанка (1B .. 128KB)".to_string());
    }
    if req.voice_chunk_index >= MAX_CHUNKS_PER_MEDIA {
        return Err("Файл слишком большой".to_string());
    }
    let chat = Chat::open(state, req)?;
    claim_upload(state, media_id, &chat.caller.username)?;
    let sealed = chat
        .with_session(|session| {
            session.encrypt_media_chunk(
                &XChaCha20Poly1305Provider,
                media_id,
                req.voice_chunk_index,
                &req.voice_chunk_data,
            )
        })?
        .map_err(|_| "Ошибка шифрования медиа".to_string())?;

    let wire_bytes_len = u32::try_from(sealed.len()).unwrap_or(u32::MAX);
    if let Some(storage) = &state.disk_storage {
        storage
            .put_voice_chunk(state.tenant_id, media_id, req.voice_chunk_index, &sealed)
            .map_err(|e| {
                tracing::error!(error = %e, "медиа не записано на диск");
                "Не удалось сохранить файл, попробуйте еще раз".to_string()
            })?;
    } else {
        state
            .ram_voice_chunks
            .insert((media_id, req.voice_chunk_index), sealed);
    }
    Ok(ClientWireResponseProto {
        voice_media_id,
        wire_bytes_len,
        ..ok_response()
    })
}

fn read_sealed(
    state: &GatewayState,
    media_id: [u8; 16],
    start: u32,
    limit: usize,
) -> Result<(Vec<Vec<u8>>, bool), String> {
    if let Some(storage) = &state.disk_storage {
        return storage
            .fetch_voice_chunks_range(state.tenant_id, media_id, start, limit)
            .map_err(|e| {
                tracing::error!(error = %e, "медиа не прочитано с диска");
                "Не удалось прочитать файл".to_string()
            });
    }
    let mut next = start;
    let mut chunks = Vec::new();
    while chunks.len() < limit
        && let Some(found) = state.ram_voice_chunks.get(&(media_id, next))
    {
        chunks.push(found.value().clone());
        next = next.saturating_add(1);
    }
    let has_more = state.ram_voice_chunks.contains_key(&(media_id, next));
    Ok((chunks, has_more))
}

pub fn fetch_chunks(state: &GatewayState, req: &ClientWireRequestProto) -> OpResult {
    let (media_id, voice_media_id) = requested_media(req)?;
    let chat = Chat::open(state, req)?;
    let limit = match req.limit as usize {
        0 => DEFAULT_FETCH_BATCH,
        n => n.min(MAX_FETCH_BATCH),
    };
    let start = req.voice_chunk_index;
    let (sealed, has_more) = read_sealed(state, media_id, start, limit)?;
    let voice_chunks = chat
        .with_session(|session| {
            (start..)
                .zip(&sealed)
                .map(|(index, chunk)| {
                    session.decrypt_media_chunk(&XChaCha20Poly1305Provider, media_id, index, chunk)
                })
                .collect::<Result<Vec<_>, _>>()
        })?
        .map_err(|_| "Файл поврежден или недоступен в этом чате".to_string())?;
    Ok(ClientWireResponseProto {
        voice_media_id,
        voice_chunks,
        has_more,
        ..ok_response()
    })
}

pub fn discard_upload(state: &GatewayState, req: &ClientWireRequestProto) -> OpResult {
    let (media_id, voice_media_id) = requested_media(req)?;
    if !owns_upload(state, media_id, &req.caller_username) {
        return Err("Отменить можно только собственную незавершенную загрузку".to_string());
    }
    wipe_media(state, media_id);
    state.pending_uploads.remove(&media_id);
    Ok(ClientWireResponseProto {
        voice_media_id,
        ..ok_response()
    })
}

fn wipe_media(state: &GatewayState, media_id: [u8; 16]) {
    if let Some(storage) = &state.disk_storage {
        if let Err(e) = storage.delete_voice_media(state.tenant_id, media_id) {
            tracing::error!(error = %e, "медиа не удалено с диска");
        }
    } else {
        state.ram_voice_chunks.retain(|(id, _), _| *id != media_id);
    }
}

pub fn wipe_payload_media(state: &GatewayState, payload: &E2eeRichMessagePayloadProto) {
    for raw in [&payload.voice_media_id, &payload.attachment_media_id] {
        if let Some(id) = parse_hex_16(raw) {
            wipe_media(state, id);
        }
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
        wipe_media(state, id);
        state.pending_uploads.remove(&id);
    }
}

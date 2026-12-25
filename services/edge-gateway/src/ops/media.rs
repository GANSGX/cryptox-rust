//! Загрузка и выдача фрагментов голосовых и файлов. Их шифрует устройство, ключ лежит
//! внутри сообщения, поэтому сервер видит только размер.
//!
//! Пока сообщение не отправлено, дописывать и удалять фрагменты может только тот, кто начал
//! загрузку. После отправки файл неизменяем и удаляется только вместе с сообщением.

use super::{OpResult, caller, chat::Chat, ok_response};
use crate::{
    hex::from_hex,
    state::{GatewayState, read_failed, save_failed},
};
use cryptox_proto::{
    ChannelId, ClientWireRequestProto, ClientWireResponseProto, EncryptedEnvelope, UserId,
};
use cryptox_storage::{ChunkOutcome, MediaId, NewChunk};

/// Часть файла и служебные данные шифра. На диске она занимает ровно одну страницу в 128 КБ.
const MAX_CHUNK_BYTES: usize = 130_000 + 64;
/// Файл в 50 МБ, если резать его так же мелко, как голосовые: по 32 000 байт.
const MAX_CHUNKS_PER_MEDIA: u32 = (50 * 1024 * 1024_u32).div_ceil(32_000);
/// Те же 50 МБ на диске, с запасом на неполные страницы.
const MAX_MEDIA_BYTES: u64 = 54 * 1024 * 1024;
const DEFAULT_FETCH_BATCH: usize = 16;
const MAX_FETCH_BATCH: usize = 32;

fn requested_media(req: &ClientWireRequestProto) -> Result<MediaId, String> {
    from_hex(&req.media_id)
        .ok_or_else(|| "Некорректный идентификатор файла (ожидается 32 hex)".to_string())
}

fn owns_upload(state: &GatewayState, id: &[u8], owner: UserId) -> Result<bool, String> {
    let Ok(id) = MediaId::try_from(id) else {
        return Ok(false);
    };
    let media = state
        .storage
        .get_media(state.tenant_id, id)
        .map_err(|e| read_failed(&e))?;
    Ok(media.is_some_and(|m| !m.is_attached && m.owner_user_id == owner.as_bytes()))
}

/// К сообщению можно приложить только собственную загрузку: иначе, удалив такое сообщение,
/// отправитель стер бы чужой файл. Хранилище проверит это еще раз при записи.
pub fn check_attachable(
    state: &GatewayState,
    channel_id: ChannelId,
    envelope: &EncryptedEnvelope,
    owner: UserId,
) -> Result<(), String> {
    let mut is_own = true;
    for id in &envelope.media_ids {
        is_own = is_own && owns_upload(state, id, owner)?;
    }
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

/// Файлы закреплены за сообщением и больше не считаются незаконченными.
pub fn note_attached(state: &GatewayState, envelope: &EncryptedEnvelope, owner: UserId) {
    for id in &envelope.media_ids {
        if let Ok(id) = MediaId::try_from(id.as_slice()) {
            state.media.attached(owner, id);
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
    let owner = caller(state, req)?.user_id;
    state
        .media
        .check(owner, media_id, req.chunk_data.len() as u64)?;
    let now_ms = GatewayState::now_ms();
    let chunk = NewChunk {
        media_id,
        index: req.chunk_index,
        data: &req.chunk_data,
        owner,
        now_ms,
        max_media_bytes: MAX_MEDIA_BYTES,
    };
    match state
        .storage
        .put_media_chunk(state.tenant_id, &chunk)
        .map_err(|e| save_failed(&e))?
    {
        ChunkOutcome::Saved { before, after } => {
            state.media.grew(owner, media_id, before, after, now_ms);
            Ok(ok_response())
        }
        ChunkOutcome::Taken => Err("Этот идентификатор медиа уже занят".to_string()),
        ChunkOutcome::TooLarge => Err("Файл слишком большой".to_string()),
    }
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
        .fetch_media_chunks(state.tenant_id, media_id, req.chunk_index, limit)
        .map_err(|e| read_failed(&e))?;
    Ok(ClientWireResponseProto {
        media_chunks,
        has_more,
        ..ok_response()
    })
}

pub fn discard_upload(state: &GatewayState, req: &ClientWireRequestProto) -> OpResult {
    let media_id = requested_media(req)?;
    if discard(state, caller(state, req)?.user_id, media_id)? {
        Ok(ok_response())
    } else {
        Err("Отменить можно только собственную незавершенную загрузку".to_string())
    }
}

fn discard(state: &GatewayState, owner: UserId, media_id: MediaId) -> Result<bool, String> {
    let removed = state
        .storage
        .discard_media(state.tenant_id, media_id, owner)
        .map_err(|e| save_failed(&e))?;
    if let Some(media) = &removed {
        state.media.removed(media, Some(media_id));
    }
    Ok(removed.is_some())
}

/// Удаляет загрузки, которые так и не стали сообщением.
pub fn purge_stale_uploads(state: &GatewayState, now_ms: u64) {
    for (owner, id) in state.media.stale(now_ms) {
        match discard(state, owner, id) {
            Ok(true) => {}
            // Файл успели отправить
            Ok(false) => state.media.attached(owner, id),
            Err(e) => tracing::error!(error = %e, "брошенная загрузка не удалена"),
        }
    }
}

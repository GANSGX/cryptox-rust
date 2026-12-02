//! Обработчики чанкового E2EE-медиа (голосовые, фото, видео, документы и аудио) и маппинг метаданных вложений.

use crate::http_server::{ClientDeviceEnclave, LivePrototypeState};
use cryptox_core::{ChatSession, XChaCha20Poly1305Provider};
use cryptox_proto::{
    ClientDecryptedMessageItemProto, ClientWireRequestProto, ClientWireResponseProto,
    E2eeRichMessagePayloadProto, EncryptionPolicy,
};
use std::sync::Arc;

const MAX_INLINE_THUMB_BYTES: usize = 32_768;
const MAX_MEDIA_CHUNK_BYTES: usize = 131_072;

fn err_resp(msg: impl Into<String>) -> ClientWireResponseProto {
    ClientWireResponseProto {
        ok: false,
        error_message: msg.into(),
        ..ClientWireResponseProto::default()
    }
}

#[must_use]
pub fn parse_hex_16(raw: &str) -> Option<[u8; 16]> {
    let clean = raw.trim();
    if clean.len() != 32 {
        return None;
    }
    let mut out = [0u8; 16];
    for (idx, slot) in out.iter_mut().enumerate() {
        let byte = u8::from_str_radix(&clean[idx * 2..idx * 2 + 2], 16).ok()?;
        *slot = byte;
    }
    Some(out)
}

pub fn ensure_enclave_peer_session(
    state: &LivePrototypeState,
    caller: &Arc<ClientDeviceEnclave>,
    peer_norm: &str,
) -> Result<bool, String> {
    if caller.sessions.contains_key(peer_norm) {
        return Ok(false);
    }
    let peer_bundle = if let Some(b) = caller.peer_bundles.get(peer_norm) {
        b.value().clone()
    } else if let Some(storage) = &state.disk_storage
        && let Ok(Some(entry)) =
            storage.get_directory_entry_by_username(state.tenant_id, peer_norm)
        && let Some(b) = &entry.public_key_bundle
    {
        caller.peer_bundles.insert(peer_norm.to_string(), b.clone());
        b.clone()
    } else if let Some(peer_enclave) = state.client_enclaves.get(peer_norm) {
        let b = peer_enclave
            .identity
            .export_public_bundle()
            .map_err(|_| "Ошибка экспорта ключей собеседника".to_string())?;
        caller.peer_bundles.insert(peer_norm.to_string(), b.clone());
        b
    } else {
        return Err("Собеседник не найден".to_string());
    };

    let new_session = ChatSession::establish_direct(
        &caller.identity,
        &peer_bundle,
        EncryptionPolicy::StrictZeroKnowledge,
        None,
    )
    .map_err(|_| "Не удалось установить X25519 E2EE сессию".to_string())?;
    caller.sessions.insert(peer_norm.to_string(), new_session);
    Ok(true)
}

pub fn handle_upload_media_chunk_op(
    state: &LivePrototypeState,
    req: &ClientWireRequestProto,
) -> ClientWireResponseProto {
    let caller_norm = state.resolve_identifier(&req.caller_username);
    let peer_norm = state.resolve_identifier(&req.peer_username);
    let raw_id = if !req.voice_media_id.trim().is_empty() {
        &req.voice_media_id
    } else {
        &req.attachment_media_id
    };
    let Some(media_id) = parse_hex_16(raw_id) else {
        return err_resp("Некорректный идентификатор медиа (ожидается 32 hex)");
    };
    if req.voice_chunk_data.is_empty() || req.voice_chunk_data.len() > MAX_MEDIA_CHUNK_BYTES {
        return err_resp("Некорректный размер медиа-чанка (1B .. 128KB)");
    }

    let Some(caller) = state.client_enclaves.get(&caller_norm).map(|r| Arc::clone(&*r)) else {
        return err_resp("Отправитель не найден");
    };
    let is_new = match ensure_enclave_peer_session(state, &caller, &peer_norm) {
        Ok(created) => created,
        Err(msg) => return err_resp(msg),
    };
    let Some(session_ref) = caller.sessions.get(&peer_norm) else {
        return err_resp("Сессия чата не найдена");
    };

    let Ok(sealed_e2ee_chunk) = session_ref.encrypt_media_chunk(
        &XChaCha20Poly1305Provider,
        media_id,
        req.voice_chunk_index,
        &req.voice_chunk_data,
    ) else {
        return err_resp("Ошибка E2EE-шифрования медиа-чанка");
    };
    drop(session_ref);

    let wire_len = sealed_e2ee_chunk.len() as u32;
    if let Some(storage) = &state.disk_storage {
        if let Err(e) =
            storage.put_voice_chunk(state.tenant_id, media_id, req.voice_chunk_index, &sealed_e2ee_chunk)
        {
            return err_resp(format!("Ошибка записи медиа-чанка на диск: {e}"));
        }
    } else {
        state
            .ram_voice_chunks
            .insert((media_id, req.voice_chunk_index), sealed_e2ee_chunk);
    }

    if is_new {
        state.sync_enclave_sessions_to_disk(&caller);
    }

    ClientWireResponseProto {
        ok: true,
        voice_media_id: raw_id.trim().to_ascii_lowercase(),
        wire_bytes_len: wire_len,
        ..ClientWireResponseProto::default()
    }
}

pub fn handle_fetch_media_chunks_op(
    state: &LivePrototypeState,
    req: &ClientWireRequestProto,
) -> ClientWireResponseProto {
    let caller_norm = state.resolve_identifier(&req.caller_username);
    let peer_norm = state.resolve_identifier(&req.peer_username);
    let raw_id = if !req.voice_media_id.trim().is_empty() {
        &req.voice_media_id
    } else {
        &req.attachment_media_id
    };
    let Some(media_id) = parse_hex_16(raw_id) else {
        return err_resp("Некорректный идентификатор медиа");
    };

    let Some(caller) = state.client_enclaves.get(&caller_norm).map(|r| Arc::clone(&*r)) else {
        return err_resp("Актор не найден");
    };
    if let Err(msg) = ensure_enclave_peer_session(state, &caller, &peer_norm) {
        return err_resp(msg);
    }
    let Some(session_ref) = caller.sessions.get(&peer_norm) else {
        return err_resp("Сессия чата не найдена");
    };

    let batch_limit = if req.limit == 0 {
        16
    } else {
        (req.limit as usize).clamp(1, 32)
    };
    let start_idx = req.voice_chunk_index;

    let (sealed_batch, has_more) = if let Some(storage) = &state.disk_storage {
        match storage.fetch_voice_chunks_range(state.tenant_id, media_id, start_idx, batch_limit) {
            Ok(res) => res,
            Err(e) => return err_resp(format!("Ошибка чтения медиа-чанков с диска: {e}")),
        }
    } else {
        let mut list = Vec::new();
        for offset in 0..batch_limit {
            let idx = start_idx.saturating_add(offset as u32);
            if let Some(found) = state.ram_voice_chunks.get(&(media_id, idx)) {
                list.push(found.value().clone());
            } else {
                break;
            }
        }
        let next_exists = state
            .ram_voice_chunks
            .contains_key(&(media_id, start_idx.saturating_add(list.len() as u32)));
        (list, next_exists)
    };

    let mut decrypted_chunks = Vec::with_capacity(sealed_batch.len());
    for (offset, sealed) in sealed_batch.iter().enumerate() {
        let idx = start_idx.saturating_add(offset as u32);
        let Ok(raw_bytes) =
            session_ref.decrypt_media_chunk(&XChaCha20Poly1305Provider, media_id, idx, sealed)
        else {
            return err_resp("Отказ проверки целостности Poly1305 при расшифровке медиа-чанка");
        };
        decrypted_chunks.push(raw_bytes);
    }

    ClientWireResponseProto {
        ok: true,
        voice_media_id: raw_id.trim().to_ascii_lowercase(),
        voice_chunks: decrypted_chunks,
        has_more,
        ..ClientWireResponseProto::default()
    }
}

pub fn handle_discard_media_upload_op(
    state: &LivePrototypeState,
    req: &ClientWireRequestProto,
) -> ClientWireResponseProto {
    let caller_norm = state.resolve_identifier(&req.caller_username);
    if !state.client_enclaves.contains_key(&caller_norm) {
        return err_resp("Отправитель не найден");
    }
    let raw_id = if !req.voice_media_id.trim().is_empty() {
        &req.voice_media_id
    } else {
        &req.attachment_media_id
    };
    let Some(media_id) = parse_hex_16(raw_id) else {
        return err_resp("Некорректный идентификатор медиа");
    };
    wipe_media_by_id(state, media_id);

    ClientWireResponseProto {
        ok: true,
        voice_media_id: raw_id.trim().to_ascii_lowercase(),
        ..ClientWireResponseProto::default()
    }
}

pub fn wipe_media_by_id(state: &LivePrototypeState, media_id: [u8; 16]) {
    if let Some(storage) = &state.disk_storage {
        let _ = storage.delete_voice_media(state.tenant_id, media_id);
    }
    state
        .ram_voice_chunks
        .retain(|(mid, _), _| *mid != media_id);
}

pub fn wipe_envelope_media_chunks(
    state: &LivePrototypeState,
    parsed: &E2eeRichMessagePayloadProto,
) {
    if let Some(mid) = parse_hex_16(&parsed.voice_media_id) {
        wipe_media_by_id(state, mid);
    }
    if let Some(mid) = parse_hex_16(&parsed.attachment_media_id) {
        wipe_media_by_id(state, mid);
    }
}

pub fn build_rich_payload_from_request(
    req: &ClientWireRequestProto,
) -> Result<E2eeRichMessagePayloadProto, &'static str> {
    let clean_voice_id = req.voice_media_id.trim().to_ascii_lowercase();
    let clean_att_id = req.attachment_media_id.trim().to_ascii_lowercase();
    if req.attachment_thumb_jpeg.len() > MAX_INLINE_THUMB_BYTES {
        return Err("Превышен размер встроенного мини-превью (макс. 32 КБ)");
    }

    let effective_text = if !req.plaintext_message.trim().is_empty() {
        req.plaintext_message.clone()
    } else if !clean_voice_id.is_empty() {
        "Голосовое сообщение".to_string()
    } else if !clean_att_id.is_empty() {
        String::new()
    } else {
        return Err("Пустое сообщение");
    };

    Ok(E2eeRichMessagePayloadProto {
        text: effective_text,
        reply_to_message_id_short: req.reply_to_message_id_short.clone(),
        reply_to_sender: req.reply_to_sender.clone(),
        reply_to_text: req.reply_to_text.clone(),
        is_edited: false,
        voice_media_id: clean_voice_id,
        voice_duration_ms: req.voice_duration_ms,
        voice_mime_type: req.voice_mime_type.clone(),
        voice_total_chunks: req.voice_total_chunks,
        voice_total_bytes: req.voice_total_bytes,
        voice_waveform: req.voice_waveform.clone(),
        attachment_media_id: clean_att_id,
        attachment_kind: req.attachment_kind.trim().to_ascii_lowercase(),
        attachment_file_name: req.attachment_file_name.trim().to_string(),
        attachment_mime_type: req.attachment_mime_type.trim().to_string(),
        attachment_total_bytes: req.attachment_total_bytes,
        attachment_total_chunks: req.attachment_total_chunks,
        attachment_width: req.attachment_width,
        attachment_height: req.attachment_height,
        attachment_duration_ms: req.attachment_duration_ms,
        attachment_thumb_jpeg: req.attachment_thumb_jpeg.clone(),
    })
}

/// Переносит поля расшифрованной полезной нагрузки (текст, цитата, голосовое, вложение) в DTO сообщения;
/// служебные поля (отправитель, шаг рэтчета, id, время) заполняются вызывающим кодом через `..`.
#[must_use]
pub fn payload_into_message_item(p: E2eeRichMessagePayloadProto) -> ClientDecryptedMessageItemProto {
    ClientDecryptedMessageItemProto {
        decrypted_text: p.text,
        reply_to_message_id_short: p.reply_to_message_id_short,
        reply_to_sender: p.reply_to_sender,
        reply_to_text: p.reply_to_text,
        is_edited: p.is_edited,
        voice_media_id: p.voice_media_id,
        voice_duration_ms: p.voice_duration_ms,
        voice_mime_type: p.voice_mime_type,
        voice_total_chunks: p.voice_total_chunks,
        voice_total_bytes: p.voice_total_bytes,
        voice_waveform: p.voice_waveform,
        attachment_media_id: p.attachment_media_id,
        attachment_kind: p.attachment_kind,
        attachment_file_name: p.attachment_file_name,
        attachment_mime_type: p.attachment_mime_type,
        attachment_total_bytes: p.attachment_total_bytes,
        attachment_total_chunks: p.attachment_total_chunks,
        attachment_width: p.attachment_width,
        attachment_height: p.attachment_height,
        attachment_duration_ms: p.attachment_duration_ms,
        attachment_thumb_jpeg: p.attachment_thumb_jpeg,
        ..ClientDecryptedMessageItemProto::default()
    }
}

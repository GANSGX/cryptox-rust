//! Содержимое сообщения: текст, цитата, голосовое и вложение.

use cryptox_proto::{
    ClientDecryptedMessageItemProto, ClientWireRequestProto, E2eeRichMessagePayloadProto,
};

const MAX_INLINE_THUMB_BYTES: usize = 32_768;

pub fn build_rich_payload_from_request(
    req: &ClientWireRequestProto,
) -> Result<E2eeRichMessagePayloadProto, String> {
    let clean_voice_id = req.voice_media_id.trim().to_ascii_lowercase();
    let clean_att_id = req.attachment_media_id.trim().to_ascii_lowercase();
    if req.attachment_thumb_jpeg.len() > MAX_INLINE_THUMB_BYTES {
        return Err("Превышен размер встроенного мини-превью (макс. 32 КБ)".to_string());
    }

    let effective_text = if !req.plaintext_message.trim().is_empty() {
        req.plaintext_message.clone()
    } else if !clean_voice_id.is_empty() {
        "Голосовое сообщение".to_string()
    } else if !clean_att_id.is_empty() {
        String::new()
    } else {
        return Err("Пустое сообщение".to_string());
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
pub fn payload_into_message_item(
    p: E2eeRichMessagePayloadProto,
) -> ClientDecryptedMessageItemProto {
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

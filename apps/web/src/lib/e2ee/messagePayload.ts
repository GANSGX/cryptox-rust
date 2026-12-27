import { ClientError } from "../errors";
import {
  PAYLOAD_SCHEMA,
  type AttachmentPayload,
  type MessagePayload,
  type VoicePayload,
} from "../proto/payloadSchema";
import { decodeMessage, encodeMessage } from "../proto/protoTable";
import type { ClientDecryptedMessageItem } from "../proto/wireTypes";
import { fromHex } from "../bytes";

/** Предел сервера 64 КБ на зашифрованное сообщение, здесь с запасом на служебные данные. */
const MAX_PAYLOAD_BYTES = 60_000;
const MAX_REPLY_CHARS = 200;
const MAX_FILE_NAME_CHARS = 255;
const MAX_AUTHOR_CHARS = 64;
const MEDIA_ID_PATTERN = /^[0-9a-f]{32}$/;
/** Какого рода файл допустим для каждого вида вложения. */
const MIME_FAMILIES = new Map([
  ["photo", "image"],
  ["video", "video"],
  ["animation", "video"],
  ["audio", "audio"],
]);
const GENERIC_MIME = "application/octet-stream";

/** Содержимое сообщения без сведений, которые добавляет сервер. */
export type MessageContent = Partial<ClientDecryptedMessageItem>;

/**
 * Тип файла назначил собеседник. Страница или рисунок SVG открылись бы как часть сайта,
 * поэтому такие типы заменяются на безопасный.
 */
function safeMime(raw: string, family: string): string {
  const mime = raw.trim().toLowerCase();
  const isSafe = /^[a-z]+\/[\w.+-]+(;\s*codecs=[\w.,"+-]+)?$/.test(mime) && !mime.includes("svg");
  return isSafe && mime.startsWith(`${family}/`) ? mime : GENERIC_MIME;
}

/**
 * Имя файла и автора тоже выбрал собеседник. Знаки, переворачивающие текст, выдали бы программу
 * за картинку: `gpj.exe` выглядело бы как `exe.jpg`.
 */
function safeName(raw: string, maxChars: number): string {
  return raw.replace(/[\p{Cc}\p{Cf}\p{Zl}\p{Zp}]/gu, "").slice(0, maxChars).trim();
}

const PHOTO_EXTENSIONS = new Map([
  ["image/png", "png"],
  ["image/gif", "gif"],
  ["image/webp", "webp"],
]);

/**
 * Фото и видео приложение называет само. Имя от собеседника не берётся: «фото» с именем
 * `photo.html` после скачивания открылось бы как страница.
 */
function fileNameOf(kind: string, mime: string, raw: string): string {
  if (kind === "photo") return `photo.${PHOTO_EXTENSIONS.get(mime) ?? "jpg"}`;
  if (kind === "video" || kind === "animation") return "video.mp4";
  return safeName(raw, MAX_FILE_NAME_CHARS);
}

function voiceFields(voice: VoicePayload): MessageContent {
  return {
    voice_media_id: voice.media_id,
    voice_media_key: voice.media_key,
    voice_duration_ms: voice.duration_ms,
    voice_mime_type: safeMime(voice.mime_type, "audio"),
    voice_total_chunks: voice.total_chunks,
    voice_total_bytes: voice.total_bytes,
    voice_waveform: voice.waveform,
  };
}

function attachmentFields(file: AttachmentPayload): MessageContent {
  const family = MIME_FAMILIES.get(file.kind);
  const kind = family ? file.kind : "document";
  const mime = family ? safeMime(file.mime_type, family) : GENERIC_MIME;
  return {
    attachment_media_id: file.media_id,
    attachment_media_key: file.media_key,
    attachment_kind: kind,
    attachment_file_name: fileNameOf(kind, mime, file.file_name),
    attachment_mime_type: mime,
    attachment_total_bytes: file.total_bytes,
    attachment_total_chunks: file.total_chunks,
    attachment_width: file.width,
    attachment_height: file.height,
    attachment_duration_ms: file.duration_ms,
    attachment_thumb_jpeg: file.thumb_jpeg,
  };
}

export interface OpenedPayload {
  content: MessageContent;
  /** Каким журнал ключей видел отправитель. */
  logView: Uint8Array;
}

export function decodePayload(bytes: Uint8Array): OpenedPayload {
  const payload = decodeMessage<MessagePayload>(PAYLOAD_SCHEMA, bytes);
  return { content: contentOf(payload), logView: payload.key_log };
}

function contentOf(payload: MessagePayload): MessageContent {
  const { voice, attachment } = payload;
  return {
    decrypted_text: payload.text,
    reply_to_message_id: payload.reply_to_message_id,
    reply_to_sender: payload.reply_to_sender,
    reply_to_text: payload.reply_to_text,
    forwarded_from: safeName(payload.forwarded_from, MAX_AUTHOR_CHARS),
    ...(voice && MEDIA_ID_PATTERN.test(voice.media_id) ? voiceFields(voice) : {}),
    ...(attachment && MEDIA_ID_PATTERN.test(attachment.media_id)
      ? attachmentFields(attachment)
      : {}),
  };
}

export function encodePayload(content: MessageContent, logView: Uint8Array): Uint8Array {
  const bytes = encodeMessage(PAYLOAD_SCHEMA, {
    text: content.decrypted_text,
    reply_to_message_id: content.reply_to_message_id,
    reply_to_sender: content.reply_to_sender,
    reply_to_text: content.reply_to_text?.slice(0, MAX_REPLY_CHARS),
    voice: content.voice_media_id && {
      media_id: content.voice_media_id,
      media_key: content.voice_media_key,
      duration_ms: content.voice_duration_ms,
      mime_type: content.voice_mime_type,
      total_chunks: content.voice_total_chunks,
      total_bytes: content.voice_total_bytes,
      waveform: content.voice_waveform,
    },
    attachment: content.attachment_media_id && {
      media_id: content.attachment_media_id,
      media_key: content.attachment_media_key,
      kind: content.attachment_kind,
      file_name: content.attachment_file_name,
      mime_type: content.attachment_mime_type,
      total_bytes: content.attachment_total_bytes,
      total_chunks: content.attachment_total_chunks,
      width: content.attachment_width,
      height: content.attachment_height,
      duration_ms: content.attachment_duration_ms,
      thumb_jpeg: content.attachment_thumb_jpeg,
    },
    key_log: logView,
    forwarded_from: content.forwarded_from?.slice(0, MAX_AUTHOR_CHARS),
  });
  if (bytes.length > MAX_PAYLOAD_BYTES) {
    throw new ClientError("Сообщение слишком длинное, отправьте его частями или файлом");
  }
  return bytes;
}

/** Номера вложений подряд. По ним сервер удаляет файлы вместе с сообщением. */
export function mediaIdsOf(content: MessageContent): Uint8Array {
  return fromHex(`${content.voice_media_id ?? ""}${content.attachment_media_id ?? ""}`);
}

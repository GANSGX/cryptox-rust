import type { MessageSchema } from "./protoTable";

// Содержимое, которое видят только собеседники и сам владелец аккаунта.
// Номера полей `PAYLOAD_SCHEMA` совпадают с `crates/cryptox-proto/src/client_wire/message.rs`.

const VOICE_SCHEMA: MessageSchema = {
  media_id: { tag: 1, type: "string" },
  media_key: { tag: 2, type: "bytes" },
  duration_ms: { tag: 3, type: "uint" },
  mime_type: { tag: 4, type: "string" },
  total_chunks: { tag: 5, type: "uint" },
  total_bytes: { tag: 6, type: "uint" },
  waveform: { tag: 7, type: "bytes" },
};

const ATTACHMENT_SCHEMA: MessageSchema = {
  media_id: { tag: 1, type: "string" },
  media_key: { tag: 2, type: "bytes" },
  kind: { tag: 3, type: "string" },
  file_name: { tag: 4, type: "string" },
  mime_type: { tag: 5, type: "string" },
  total_bytes: { tag: 6, type: "uint" },
  total_chunks: { tag: 7, type: "uint" },
  width: { tag: 8, type: "uint" },
  height: { tag: 9, type: "uint" },
  duration_ms: { tag: 10, type: "uint" },
  thumb_jpeg: { tag: 11, type: "bytes" },
};

export const PAYLOAD_SCHEMA: MessageSchema = {
  text: { tag: 1, type: "string" },
  reply_to_message_id: { tag: 2, type: "string" },
  reply_to_sender: { tag: 3, type: "string" },
  reply_to_text: { tag: 4, type: "string" },
  voice: { tag: 5, type: VOICE_SCHEMA },
  attachment: { tag: 6, type: ATTACHMENT_SCHEMA },
  key_log: { tag: 7, type: "bytes" },
  forwarded_from: { tag: 8, type: "string" },
};

export interface VoicePayload {
  media_id: string;
  media_key: Uint8Array;
  duration_ms: number;
  mime_type: string;
  total_chunks: number;
  total_bytes: number;
  waveform: Uint8Array;
}

export interface AttachmentPayload {
  media_id: string;
  media_key: Uint8Array;
  kind: string;
  file_name: string;
  mime_type: string;
  total_bytes: number;
  total_chunks: number;
  width: number;
  height: number;
  duration_ms: number;
  thumb_jpeg: Uint8Array;
}

export interface MessagePayload {
  text: string;
  reply_to_message_id: string;
  reply_to_sender: string;
  reply_to_text: string;
  voice?: VoicePayload;
  attachment?: AttachmentPayload;
  /** Каким журнал ключей видит отправитель. */
  key_log: Uint8Array;
  /** Имя автора, если сообщение переслано. */
  forwarded_from: string;
}

const PIN_SCHEMA: MessageSchema = {
  username: { tag: 1, type: "string" },
  fingerprint: { tag: 2, type: "bytes" },
  version: { tag: 3, type: "uint" },
  generation: { tag: 4, type: "uint" },
  unverified: { tag: 5, type: "bytes", repeated: true },
};

/** Личные данные аккаунта: лежат на сервере зашифрованными. */
export const PRIVATE_DATA_SCHEMA: MessageSchema = {
  pins: { tag: 1, type: PIN_SCHEMA, repeated: true },
  key_log: { tag: 2, type: "bytes" },
  pinned_chats: { tag: 3, type: "string", repeated: true },
  pinned_at_ms: { tag: 4, type: "uint" },
};

export interface KeyPin {
  username: string;
  fingerprint: Uint8Array;
  version: number;
  /** В каком поколении журнала ключи подтверждены. Ноль: их надо подтвердить. */
  generation: number;
  /** Другие ключи, которые запомнили устройства. Журнал обязан знать и их. */
  unverified: Uint8Array[];
}

export interface PrivateData {
  pins: KeyPin[];
  /** Что аккаунт помнит о журнале ключей. */
  key_log: Uint8Array;
  /** Закреплённые чаты сверху вниз. */
  pinned_chats: string[];
  /** Когда закрепляли в последний раз: действует более поздний список. */
  pinned_at_ms: number;
}

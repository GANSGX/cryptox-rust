import type { MessageSchema } from "./protoTable";

// Номера полей совпадают с `crates/cryptox-proto/src/client_wire.rs`.
// Поля, которые клиенту не нужны, здесь не перечислены: при чтении они пропускаются.

const MESSAGE_ITEM_SCHEMA: MessageSchema = {
  sender_username: { tag: 1, type: "string" },
  ratchet_step: { tag: 2, type: "uint" },
  message_id_short: { tag: 3, type: "string" },
  timestamp_ms: { tag: 4, type: "uint" },
  is_read_by_peer: { tag: 5, type: "bool" },
  decrypted_text: { tag: 6, type: "string" },
  reply_to_message_id_short: { tag: 11, type: "string" },
  reply_to_sender: { tag: 12, type: "string" },
  reply_to_text: { tag: 13, type: "string" },
  is_edited: { tag: 14, type: "bool" },
  voice_media_id: { tag: 15, type: "string" },
  voice_duration_ms: { tag: 16, type: "uint" },
  voice_mime_type: { tag: 17, type: "string" },
  voice_total_chunks: { tag: 18, type: "uint" },
  voice_total_bytes: { tag: 19, type: "uint" },
  voice_waveform: { tag: 20, type: "bytes" },
  attachment_media_id: { tag: 21, type: "string" },
  attachment_kind: { tag: 22, type: "string" },
  attachment_file_name: { tag: 23, type: "string" },
  attachment_mime_type: { tag: 24, type: "string" },
  attachment_total_bytes: { tag: 25, type: "uint" },
  attachment_total_chunks: { tag: 26, type: "uint" },
  attachment_width: { tag: 27, type: "uint" },
  attachment_height: { tag: 28, type: "uint" },
  attachment_duration_ms: { tag: 29, type: "uint" },
  attachment_thumb_jpeg: { tag: 30, type: "bytes" },
};

const DIRECTORY_PEER_SCHEMA: MessageSchema = {
  username: { tag: 1, type: "string" },
  display_name: { tag: 2, type: "string" },
  is_online: { tag: 9, type: "bool" },
  last_seen_ms: { tag: 10, type: "uint" },
  last_message: { tag: 11, type: MESSAGE_ITEM_SCHEMA },
  unread_count: { tag: 12, type: "uint" },
};

const DEVICE_KEY_PACKAGE_SCHEMA: MessageSchema = {
  device_id: { tag: 1, type: "bytes" },
  key_package: { tag: 2, type: "bytes" },
};

const SEALED_DELIVERY_SCHEMA: MessageSchema = {
  recipient_username: { tag: 1, type: "string" },
  recipient_device_id: { tag: 2, type: "bytes" },
  payload: { tag: 3, type: "bytes" },
};

const SEALED_ITEM_SCHEMA: MessageSchema = {
  sequence: { tag: 1, type: "uint" },
  sender_username: { tag: 2, type: "string" },
  timestamp_ms: { tag: 3, type: "uint" },
  payload: { tag: 4, type: "bytes" },
};

export const REQUEST_SCHEMA: MessageSchema = {
  op: { tag: 1, type: "uint" },
  caller_username: { tag: 2, type: "string" },
  peer_username: { tag: 3, type: "string" },
  email: { tag: 4, type: "string" },
  display_name: { tag: 5, type: "string" },
  password: { tag: 6, type: "string" },
  recovery_key: { tag: 7, type: "string" },
  domain: { tag: 8, type: "string" },
  search_query: { tag: 9, type: "string" },
  plaintext_message: { tag: 10, type: "string" },
  target_message_id_short: { tag: 11, type: "string" },
  reply_to_message_id_short: { tag: 12, type: "string" },
  reply_to_sender: { tag: 13, type: "string" },
  reply_to_text: { tag: 14, type: "string" },
  delete_for_everyone: { tag: 15, type: "bool" },
  date_from_ms: { tag: 16, type: "uint" },
  date_to_ms: { tag: 17, type: "uint" },
  before_message_id_short: { tag: 18, type: "string" },
  limit: { tag: 19, type: "uint" },
  voice_media_id: { tag: 20, type: "string" },
  voice_chunk_index: { tag: 21, type: "uint" },
  voice_total_chunks: { tag: 22, type: "uint" },
  voice_chunk_data: { tag: 23, type: "bytes" },
  voice_duration_ms: { tag: 24, type: "uint" },
  voice_mime_type: { tag: 25, type: "string" },
  voice_total_bytes: { tag: 26, type: "uint" },
  voice_waveform: { tag: 27, type: "bytes" },
  attachment_media_id: { tag: 28, type: "string" },
  attachment_kind: { tag: 29, type: "string" },
  attachment_file_name: { tag: 30, type: "string" },
  attachment_mime_type: { tag: 31, type: "string" },
  attachment_total_bytes: { tag: 32, type: "uint" },
  attachment_total_chunks: { tag: 33, type: "uint" },
  attachment_width: { tag: 34, type: "uint" },
  attachment_height: { tag: 35, type: "uint" },
  attachment_duration_ms: { tag: 36, type: "uint" },
  attachment_thumb_jpeg: { tag: 37, type: "bytes" },
  device_id: { tag: 38, type: "bytes" },
  key_packages: { tag: 39, type: "bytes", repeated: true },
  last_resort_key_package: { tag: 40, type: "bytes" },
  sealed_deliveries: { tag: 41, type: SEALED_DELIVERY_SCHEMA, repeated: true },
  acknowledged_sequence: { tag: 42, type: "uint" },
};

export const RESPONSE_SCHEMA: MessageSchema = {
  ok: { tag: 1, type: "bool" },
  error_message: { tag: 2, type: "string" },
  username: { tag: 3, type: "string" },
  display_name: { tag: 4, type: "string" },
  recovery_key: { tag: 5, type: "string" },
  ratchet_step: { tag: 8, type: "uint" },
  peers: { tag: 16, type: DIRECTORY_PEER_SCHEMA, repeated: true },
  messages: { tag: 17, type: MESSAGE_ITEM_SCHEMA, repeated: true },
  has_more: { tag: 18, type: "bool" },
  next_before_message_id_short: { tag: 19, type: "string" },
  voice_media_id: { tag: 20, type: "string" },
  voice_chunks: { tag: 21, type: "bytes", repeated: true },
  voice_total_chunks: { tag: 22, type: "uint" },
  device_key_packages: { tag: 23, type: DEVICE_KEY_PACKAGE_SCHEMA, repeated: true },
  sealed_items: { tag: 24, type: SEALED_ITEM_SCHEMA, repeated: true },
  key_packages_left: { tag: 25, type: "uint" },
  is_device_known: { tag: 26, type: "bool" },
};

export const WS_EVENT_SCHEMA: MessageSchema = {
  event_type: { tag: 1, type: "string" },
  sender: { tag: 2, type: "string" },
  recipient: { tag: 3, type: "string" },
  wire_bytes_len: { tag: 4, type: "uint" },
  timestamp_ms: { tag: 5, type: "uint" },
};

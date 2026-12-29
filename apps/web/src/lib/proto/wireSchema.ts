import type { MessageSchema } from "./protoTable";

// Номера полей совпадают с `crates/cryptox-proto/src/client_wire/`.
// Конверты, ключи и сейфы для клиента просто байты: их разбирает и проверяет модуль шифрования.

const AUTH_REQUEST_SCHEMA: MessageSchema = {
  credential: { tag: 1, type: "uint" },
  login_id: { tag: 2, type: "bytes" },
  opaque_message: { tag: 3, type: "bytes" },
  opaque_recovery_message: { tag: 4, type: "bytes" },
  email: { tag: 5, type: "string" },
  display_name: { tag: 6, type: "string" },
  public_keys: { tag: 7, type: "bytes" },
  password_vault: { tag: 8, type: "bytes" },
  recovery_vault: { tag: 9, type: "bytes" },
  previous_master: { tag: 10, type: "bytes" },
  opaque_new_password: { tag: 11, type: "bytes" },
};

const AUTH_RESPONSE_SCHEMA: MessageSchema = {
  login_id: { tag: 1, type: "bytes" },
  opaque_message: { tag: 2, type: "bytes" },
  opaque_recovery_message: { tag: 3, type: "bytes" },
  tenant_id: { tag: 4, type: "bytes" },
  vault: { tag: 5, type: "bytes" },
  previous_masters: { tag: 6, type: "bytes" },
  opaque_new_password: { tag: 7, type: "bytes" },
};

const DEVICE_SCHEMA: MessageSchema = {
  id: { tag: 1, type: "bytes" },
  name: { tag: 2, type: "string" },
  last_used_ms: { tag: 3, type: "uint" },
  is_current: { tag: 4, type: "bool" },
  can_end: { tag: 5, type: "bool" },
  created_ms: { tag: 6, type: "uint" },
  model: { tag: 7, type: "string" },
  address: { tag: 8, type: "string" },
  country: { tag: 9, type: "string" },
  city: { tag: 10, type: "string" },
  is_local: { tag: 11, type: "bool" },
  is_vpn: { tag: 12, type: "bool" },
};

const LOGIN_NOTICE_SCHEMA: MessageSchema = {
  id: { tag: 1, type: "bytes" },
  name: { tag: 2, type: "string" },
  created_ms: { tag: 3, type: "uint" },
  country: { tag: 4, type: "string" },
  city: { tag: 5, type: "string" },
  is_local: { tag: 6, type: "bool" },
  is_vpn: { tag: 7, type: "bool" },
  state: { tag: 8, type: "uint" },
  is_own: { tag: 9, type: "bool" },
  can_end: { tag: 10, type: "bool" },
  can_confirm: { tag: 11, type: "bool" },
};

const STORED_MESSAGE_SCHEMA: MessageSchema = {
  envelope: { tag: 1, type: "bytes" },
  is_read_by_peer: { tag: 2, type: "bool" },
};

const DIRECTORY_PEER_SCHEMA: MessageSchema = {
  username: { tag: 1, type: "string" },
  display_name: { tag: 2, type: "string" },
  is_online: { tag: 3, type: "bool" },
  last_seen_ms: { tag: 4, type: "uint" },
  unread_count: { tag: 5, type: "uint" },
  last_message: { tag: 6, type: STORED_MESSAGE_SCHEMA },
  last_message_key: { tag: 7, type: "bytes" },
  public_keys: { tag: 8, type: "bytes" },
};

export const REQUEST_SCHEMA: MessageSchema = {
  op: { tag: 1, type: "uint" },
  caller_username: { tag: 2, type: "string" },
  peer_username: { tag: 3, type: "string" },
  auth: { tag: 4, type: AUTH_REQUEST_SCHEMA },
  search_query: { tag: 5, type: "string" },
  envelope: { tag: 6, type: "bytes" },
  chat_key: { tag: 7, type: "bytes" },
  target_message_id: { tag: 8, type: "string" },
  delete_for_everyone: { tag: 9, type: "bool" },
  before_message_id: { tag: 10, type: "string" },
  date_from_ms: { tag: 11, type: "uint" },
  date_to_ms: { tag: 12, type: "uint" },
  limit: { tag: 13, type: "uint" },
  media_id: { tag: 14, type: "string" },
  chunk_index: { tag: 15, type: "uint" },
  chunk_data: { tag: 16, type: "bytes" },
  private_data: { tag: 17, type: "bytes" },
  include_keys: { tag: 18, type: "bool" },
  after_epoch: { tag: 19, type: "uint" },
  known_log: { tag: 20, type: "bytes" },
  peer_log_size: { tag: 21, type: "uint" },
  log_epoch: { tag: 22, type: "uint" },
  device_id: { tag: 23, type: "bytes" },
  display_name: { tag: 24, type: "string" },
};

export const RESPONSE_SCHEMA: MessageSchema = {
  ok: { tag: 1, type: "bool" },
  error_message: { tag: 2, type: "string" },
  server_time_ms: { tag: 3, type: "uint" },
  username: { tag: 4, type: "string" },
  display_name: { tag: 5, type: "string" },
  auth: { tag: 6, type: AUTH_RESPONSE_SCHEMA },
  peers: { tag: 7, type: DIRECTORY_PEER_SCHEMA, repeated: true },
  messages: { tag: 8, type: STORED_MESSAGE_SCHEMA, repeated: true },
  has_more: { tag: 9, type: "bool" },
  next_before_message_id: { tag: 10, type: "string" },
  chat_keys: { tag: 11, type: "bytes", repeated: true },
  media_chunks: { tag: 12, type: "bytes", repeated: true },
  private_data: { tag: 13, type: "bytes" },
  public_keys: { tag: 14, type: "bytes" },
  key_log: { tag: 15, type: "bytes" },
  key_log_audit: { tag: 16, type: "bytes" },
  keys_outdated: { tag: 17, type: "bool" },
  devices: { tag: 18, type: DEVICE_SCHEMA, repeated: true },
  limited_until_ms: { tag: 19, type: "uint" },
  place_source: { tag: 20, type: "string" },
  login_notices: { tag: 21, type: LOGIN_NOTICE_SCHEMA, repeated: true },
};

export const WS_EVENT_SCHEMA: MessageSchema = {
  event_type: { tag: 1, type: "string" },
  sender: { tag: 2, type: "string" },
  recipient: { tag: 3, type: "string" },
  wire_bytes_len: { tag: 4, type: "uint" },
  timestamp_ms: { tag: 5, type: "uint" },
};

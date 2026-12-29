export const ClientWireOp = {
  Unspecified: 0,
  StartLogin: 1,
  FinishLogin: 2,
  StartRegister: 3,
  FinishRegister: 4,
  StartPasswordReset: 5,
  FinishPasswordReset: 6,
  CheckUsername: 7,
  SsoLogin: 8,
  GetState: 20,
  SearchDirectory: 21,
  FetchChatKeys: 22,
  PublishChatKey: 23,
  SendChatMessage: 24,
  FetchChatHistory: 25,
  MarkChatRead: 26,
  EditChatMessage: 27,
  DeleteChatMessage: 28,
  UploadMediaChunk: 29,
  FetchMediaChunks: 30,
  DiscardMediaUpload: 31,
  FetchPrivateData: 32,
  StorePrivateData: 33,
  FetchKeyLog: 34,
  AuditKeyLog: 35,
  ListDevices: 36,
  EndDevice: 37,
  EndOtherDevices: 38,
  ChangeDisplayName: 39,
  StartPasswordChange: 40,
  FinishPasswordChange: 41,
  FetchLoginNotices: 42,
  ConfirmLogin: 43,
} as const;

export type ClientWireOpCode = (typeof ClientWireOp)[keyof typeof ClientWireOp];

/** Чем человек подтверждает вход. */
export const CredentialKind = { Password: 0, RecoveryKey: 1 } as const;

export type AttachmentKind = "photo" | "video" | "animation" | "document" | "audio";

export interface AuthRequest {
  credential?: number;
  login_id?: Uint8Array;
  opaque_message?: Uint8Array;
  opaque_recovery_message?: Uint8Array;
  email?: string;
  display_name?: string;
  public_keys?: Uint8Array;
  password_vault?: Uint8Array;
  recovery_vault?: Uint8Array;
  previous_master?: Uint8Array;
  opaque_new_password?: Uint8Array;
}

export interface AuthResponse {
  login_id: Uint8Array;
  opaque_message: Uint8Array;
  opaque_recovery_message: Uint8Array;
  tenant_id: Uint8Array;
  vault: Uint8Array;
  previous_masters: Uint8Array;
  opaque_new_password: Uint8Array;
}

export interface ClientWireRequest {
  op: ClientWireOpCode;
  caller_username?: string;
  peer_username?: string;
  auth?: AuthRequest;
  search_query?: string;
  envelope?: Uint8Array;
  chat_key?: Uint8Array;
  target_message_id?: string;
  delete_for_everyone?: boolean;
  before_message_id?: string;
  date_from_ms?: number;
  date_to_ms?: number;
  limit?: number;
  media_id?: string;
  chunk_index?: number;
  chunk_data?: Uint8Array;
  private_data?: Uint8Array;
  include_keys?: boolean;
  after_epoch?: number;
  known_log?: Uint8Array;
  peer_log_size?: number;
  log_epoch?: number;
  device_id?: Uint8Array;
  display_name?: string;
}

/** Зашифрованное сообщение, каким его хранит сервер. */
export interface StoredMessage {
  envelope: Uint8Array;
  is_read_by_peer: boolean;
}

/** Примерное место по адресу. Неизвестное пусто. */
export interface WirePlace {
  /** Код страны, например `RU`. */
  country: string;
  city: string;
  is_local: boolean;
  is_vpn: boolean;
}

/** Чем закончился вход, о котором уведомили. */
export const LoginState = {
  /** Устройство в аккаунте, хозяин ещё не ответил. */
  Open: 0,
  Confirmed: 1,
  /** Вход завершил хозяин. */
  Ended: 2,
  /** Устройство вышло само, или срок входа истёк. */
  Left: 3,
} as const;

/** Уведомление о входе. Возможности посчитаны для этого устройства. */
export interface WireLoginNotice extends WirePlace {
  /** Тот же номер, что в списке устройств. */
  id: Uint8Array;
  name: string;
  created_ms: number;
  state: number;
  is_own: boolean;
  can_end: boolean;
  can_confirm: boolean;
}

/** Вход в аккаунт с одного устройства. */
export interface WireDevice extends WirePlace {
  id: Uint8Array;
  /** Например «Chrome 143, Windows 11». Пусто, если узнать не удалось. */
  name: string;
  last_used_ms: number;
  is_current: boolean;
  can_end: boolean;
  /** Когда с устройства вошли. */
  created_ms: number;
  model: string;
  address: string;
}

/** Карточка чата, какой ее присылает сервер. */
export interface WireDirectoryPeer {
  username: string;
  display_name: string;
  is_online: boolean;
  last_seen_ms: number;
  unread_count: number;
  last_message?: StoredMessage;
  last_message_key: Uint8Array;
  public_keys: Uint8Array;
}

export interface ClientDirectoryPeer {
  username: string;
  display_name: string;
  is_online: boolean;
  last_seen_ms: number;
  /** Последнее сообщение чата, приходит только в списке чатов. */
  last_message?: ClientDecryptedMessageItem;
  unread_count: number;
}

/** Расшифрованное на этом устройстве сообщение. */
export interface ClientDecryptedMessageItem {
  sender_username: string;
  message_id: string;
  timestamp_ms: number;
  is_read_by_peer: boolean;
  decrypted_text: string;
  reply_to_message_id: string;
  reply_to_sender: string;
  reply_to_text: string;
  is_edited: boolean;
  /** Конверт с сервера: нужен, чтобы заменить сообщение правкой. */
  envelope?: Uint8Array;
  /** Сообщение не прошло проверку или зашифровано недоступным ключом. */
  is_undecryptable?: boolean;
  /** Имя автора, если сообщение переслано. Его вписал тот, кто переслал. */
  forwarded_from?: string;
  voice_media_id?: string;
  voice_media_key?: Uint8Array;
  voice_duration_ms?: number;
  voice_mime_type?: string;
  voice_total_chunks?: number;
  voice_total_bytes?: number;
  voice_waveform?: Uint8Array;
  attachment_media_id?: string;
  attachment_media_key?: Uint8Array;
  attachment_kind?: string;
  attachment_file_name?: string;
  attachment_mime_type?: string;
  attachment_total_bytes?: number;
  attachment_total_chunks?: number;
  attachment_width?: number;
  attachment_height?: number;
  attachment_duration_ms?: number;
  attachment_thumb_jpeg?: Uint8Array;
}

export interface ClientWireResponse {
  /** Ответ не получен: сервер недоступен или запрос не дошел. */
  is_offline: boolean;
  ok: boolean;
  error_message: string;
  server_time_ms: number;
  username: string;
  display_name: string;
  auth?: AuthResponse;
  peers: WireDirectoryPeer[];
  messages: StoredMessage[];
  has_more: boolean;
  next_before_message_id: string;
  chat_keys: Uint8Array[];
  media_chunks: Uint8Array[];
  private_data: Uint8Array;
  public_keys: Uint8Array;
  key_log: Uint8Array;
  key_log_audit: Uint8Array;
  /** У кого-то из участников чата сменились ключи: их надо получить и повторить запрос. */
  keys_outdated: boolean;
  devices: WireDevice[];
  /** До какого времени этому устройству нельзя менять пароль и завершать более ранние входы. */
  limited_until_ms: number;
  /** Сайт базы городов. Пусто, если места на этом сервере не определяются. */
  place_source: string;
  /** Уведомления о входах, от старых к новым. */
  login_notices: WireLoginNotice[];
}

export interface ClientWireWsEvent {
  event_type: string;
  sender: string;
  recipient: string;
  wire_bytes_len: number;
  timestamp_ms: number;
}

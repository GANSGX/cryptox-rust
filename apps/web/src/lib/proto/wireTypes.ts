export const ClientWireOp = {
  Unspecified: 0,
  Login: 1,
  Register: 2,
  SsoLogin: 3,
  RecoverPassword: 4,
  GetState: 5,
  SearchDirectory: 6,
  SendChatMessage: 7,
  FetchChatHistory: 8,
  MarkChatRead: 9,
  CloudSyncNewDevice: 10,
  CheckUsername: 11,
  EditChatMessage: 12,
  DeleteChatMessage: 13,
  SearchChatMessages: 14,
  UploadVoiceChunk: 15,
  FetchVoiceChunks: 16,
  DiscardVoiceUpload: 17,
  PublishKeyPackages: 18,
  ClaimKeyPackages: 19,
  SendSealed: 20,
  FetchSealed: 21,
} as const;

export type ClientWireOpCode = (typeof ClientWireOp)[keyof typeof ClientWireOp];

export type AttachmentKind = "photo" | "video" | "document" | "audio";

export interface ClientWireRequest {
  op: ClientWireOpCode;
  caller_username?: string;
  peer_username?: string;
  email?: string;
  display_name?: string;
  password?: string;
  recovery_key?: string;
  domain?: string;
  search_query?: string;
  plaintext_message?: string;
  target_message_id_short?: string;
  reply_to_message_id_short?: string;
  reply_to_sender?: string;
  reply_to_text?: string;
  delete_for_everyone?: boolean;
  date_from_ms?: number;
  date_to_ms?: number;
  before_message_id_short?: string;
  limit?: number;
  voice_media_id?: string;
  voice_chunk_index?: number;
  voice_total_chunks?: number;
  voice_chunk_data?: Uint8Array;
  voice_duration_ms?: number;
  voice_mime_type?: string;
  voice_total_bytes?: number;
  voice_waveform?: Uint8Array;
  attachment_media_id?: string;
  attachment_kind?: AttachmentKind;
  attachment_file_name?: string;
  attachment_mime_type?: string;
  attachment_total_bytes?: number;
  attachment_total_chunks?: number;
  attachment_width?: number;
  attachment_height?: number;
  attachment_duration_ms?: number;
  attachment_thumb_jpeg?: Uint8Array;
  device_id?: Uint8Array;
  key_packages?: Uint8Array[];
  last_resort_key_package?: Uint8Array;
  sealed_deliveries?: SealedDelivery[];
  acknowledged_sequence?: number;
}

/** Конверт для одного устройства получателя. */
export interface SealedDelivery {
  recipient_username: string;
  recipient_device_id: Uint8Array;
  payload: Uint8Array;
}

/** Конверт из почтового ящика этого устройства. */
export interface SealedItem {
  sequence: number;
  sender_username: string;
  timestamp_ms: number;
  payload: Uint8Array;
}

export interface DeviceKeyPackage {
  device_id: Uint8Array;
  key_package: Uint8Array;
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

export interface ClientDecryptedMessageItem {
  sender_username: string;
  ratchet_step: number;
  message_id_short: string;
  timestamp_ms: number;
  is_read_by_peer: boolean;
  decrypted_text: string;
  reply_to_message_id_short: string;
  reply_to_sender: string;
  reply_to_text: string;
  is_edited: boolean;
  voice_media_id?: string;
  voice_duration_ms?: number;
  voice_mime_type?: string;
  voice_total_chunks?: number;
  voice_total_bytes?: number;
  voice_waveform?: Uint8Array;
  attachment_media_id?: string;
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
  username: string;
  display_name: string;
  recovery_key: string;
  ratchet_step: number;
  peers: ClientDirectoryPeer[];
  messages: ClientDecryptedMessageItem[];
  has_more: boolean;
  next_before_message_id_short: string;
  voice_media_id: string;
  voice_chunks: Uint8Array[];
  voice_total_chunks: number;
  device_key_packages: DeviceKeyPackage[];
  sealed_items: SealedItem[];
  key_packages_left: number;
  is_device_known: boolean;
}

export interface ClientWireWsEvent {
  event_type: string;
  sender: string;
  recipient: string;
  wire_bytes_len: number;
  timestamp_ms: number;
}

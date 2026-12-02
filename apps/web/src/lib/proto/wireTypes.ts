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
}

export interface ClientDirectoryPeer {
  username: string;
  display_name: string;
  key_version: number;
  transparency_seq: number;
  ed25519_pub_hex_short: string;
  x25519_pub_hex_short: string;
  device_number: number;
  vault_version: number;
  is_online: boolean;
  last_seen_ms: number;
}

export interface ClientDecryptedMessageItem {
  sender_username: string;
  ratchet_step: number;
  message_id_short: string;
  timestamp_ms: number;
  is_read_by_peer: boolean;
  decrypted_text: string;
  wire_bytes_len: number;
  nonce_hex: string;
  ciphertext_hex: string;
  signature_hex_short: string;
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
  ok: boolean;
  error_message: string;
  username: string;
  display_name: string;
  recovery_key: string;
  channel_id_hex: string;
  wire_bytes_len: number;
  ratchet_step: number;
  device_number: number;
  vault_version: number;
  storage_l1_hits: number;
  storage_l2_reads: number;
  storage_disk_commits: number;
  storage_records_written: number;
  absorbed_sidecar_failures: number;
  peers: ClientDirectoryPeer[];
  messages: ClientDecryptedMessageItem[];
  has_more: boolean;
  next_before_message_id_short: string;
  voice_media_id: string;
  voice_chunks: Uint8Array[];
  voice_total_chunks: number;
}

export interface ClientWireWsEvent {
  event_type: string;
  sender: string;
  recipient: string;
  wire_bytes_len: number;
  timestamp_ms: number;
}

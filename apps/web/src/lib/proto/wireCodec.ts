import {
  ClientWireRequestProtoType,
  ClientWireResponseProtoType,
  ClientWireWsEventProtoType,
} from "./wireSchema";
import type {
  ClientDecryptedMessageItem,
  ClientWireRequest,
  ClientWireResponse,
  ClientWireWsEvent,
} from "./wireTypes";

function toNum(v: unknown): number {
  if (typeof v === "number") return v;
  if (typeof v === "string") return Number(v) || 0;
  if (v && typeof (v as { toNumber?: () => number }).toNumber === "function") {
    return (v as { toNumber: () => number }).toNumber();
  }
  return 0;
}

function toBytes(v: unknown): Uint8Array {
  if (v instanceof Uint8Array) return v;
  if (Array.isArray(v)) return new Uint8Array(v);
  return new Uint8Array(0);
}

export function encodeClientWireRequest(req: ClientWireRequest): Uint8Array {
  const empty = new Uint8Array(0);
  const msg = ClientWireRequestProtoType.create({
    op: req.op,
    caller_username: req.caller_username ?? "",
    peer_username: req.peer_username ?? "",
    email: req.email ?? "",
    display_name: req.display_name ?? "",
    password: req.password ?? "",
    recovery_key: req.recovery_key ?? "",
    domain: req.domain ?? "",
    search_query: req.search_query ?? "",
    plaintext_message: req.plaintext_message ?? "",
    target_message_id_short: req.target_message_id_short ?? "",
    reply_to_message_id_short: req.reply_to_message_id_short ?? "",
    reply_to_sender: req.reply_to_sender ?? "",
    reply_to_text: req.reply_to_text ?? "",
    delete_for_everyone: Boolean(req.delete_for_everyone),
    date_from_ms: req.date_from_ms ?? 0,
    date_to_ms: req.date_to_ms ?? 0,
    before_message_id_short: req.before_message_id_short ?? "",
    limit: req.limit ?? 0,
    voice_media_id: req.voice_media_id ?? "",
    voice_chunk_index: req.voice_chunk_index ?? 0,
    voice_total_chunks: req.voice_total_chunks ?? 0,
    voice_chunk_data: req.voice_chunk_data ?? empty,
    voice_duration_ms: req.voice_duration_ms ?? 0,
    voice_mime_type: req.voice_mime_type ?? "",
    voice_total_bytes: req.voice_total_bytes ?? 0,
    voice_waveform: req.voice_waveform ?? empty,
    attachment_media_id: req.attachment_media_id ?? "",
    attachment_kind: req.attachment_kind ?? "",
    attachment_file_name: req.attachment_file_name ?? "",
    attachment_mime_type: req.attachment_mime_type ?? "",
    attachment_total_bytes: req.attachment_total_bytes ?? 0,
    attachment_total_chunks: req.attachment_total_chunks ?? 0,
    attachment_width: req.attachment_width ?? 0,
    attachment_height: req.attachment_height ?? 0,
    attachment_duration_ms: req.attachment_duration_ms ?? 0,
    attachment_thumb_jpeg: req.attachment_thumb_jpeg ?? empty,
  });
  return ClientWireRequestProtoType.encode(msg).finish();
}

function decodeMessageItem(m: Record<string, unknown>): ClientDecryptedMessageItem {
  return {
    sender_username: String(m.sender_username ?? ""),
    ratchet_step: toNum(m.ratchet_step),
    message_id_short: String(m.message_id_short ?? ""),
    timestamp_ms: toNum(m.timestamp_ms),
    is_read_by_peer: Boolean(m.is_read_by_peer),
    decrypted_text: String(m.decrypted_text ?? ""),
    wire_bytes_len: toNum(m.wire_bytes_len),
    nonce_hex: String(m.nonce_hex ?? ""),
    ciphertext_hex: String(m.ciphertext_hex ?? ""),
    signature_hex_short: String(m.signature_hex_short ?? ""),
    reply_to_message_id_short: String(m.reply_to_message_id_short ?? ""),
    reply_to_sender: String(m.reply_to_sender ?? ""),
    reply_to_text: String(m.reply_to_text ?? ""),
    is_edited: Boolean(m.is_edited),
    voice_media_id: String(m.voice_media_id ?? ""),
    voice_duration_ms: toNum(m.voice_duration_ms),
    voice_mime_type: String(m.voice_mime_type ?? ""),
    voice_total_chunks: toNum(m.voice_total_chunks),
    voice_total_bytes: toNum(m.voice_total_bytes),
    voice_waveform: toBytes(m.voice_waveform),
    attachment_media_id: String(m.attachment_media_id ?? ""),
    attachment_kind: String(m.attachment_kind ?? ""),
    attachment_file_name: String(m.attachment_file_name ?? ""),
    attachment_mime_type: String(m.attachment_mime_type ?? ""),
    attachment_total_bytes: toNum(m.attachment_total_bytes),
    attachment_total_chunks: toNum(m.attachment_total_chunks),
    attachment_width: toNum(m.attachment_width),
    attachment_height: toNum(m.attachment_height),
    attachment_duration_ms: toNum(m.attachment_duration_ms),
    attachment_thumb_jpeg: toBytes(m.attachment_thumb_jpeg),
  };
}

export function decodeClientWireResponse(bytes: Uint8Array): ClientWireResponse {
  const decoded = ClientWireResponseProtoType.decode(bytes);
  const raw = ClientWireResponseProtoType.toObject(decoded, {
    defaults: true,
    arrays: true,
    longs: Number,
    bytes: Uint8Array,
  }) as Record<string, unknown>;

  const rawPeers = Array.isArray(raw.peers) ? raw.peers : [];
  const rawMsgs = Array.isArray(raw.messages) ? raw.messages : [];
  const rawVoiceChunks = Array.isArray(raw.voice_chunks) ? raw.voice_chunks : [];

  return {
    ok: Boolean(raw.ok),
    error_message: String(raw.error_message ?? ""),
    username: String(raw.username ?? ""),
    display_name: String(raw.display_name ?? ""),
    recovery_key: String(raw.recovery_key ?? ""),
    channel_id_hex: String(raw.channel_id_hex ?? ""),
    wire_bytes_len: toNum(raw.wire_bytes_len),
    ratchet_step: toNum(raw.ratchet_step),
    device_number: toNum(raw.device_number),
    vault_version: toNum(raw.vault_version),
    storage_l1_hits: toNum(raw.storage_l1_hits),
    storage_l2_reads: toNum(raw.storage_l2_reads),
    storage_disk_commits: toNum(raw.storage_disk_commits),
    storage_records_written: toNum(raw.storage_records_written),
    absorbed_sidecar_failures: toNum(raw.absorbed_sidecar_failures),
    has_more: Boolean(raw.has_more),
    next_before_message_id_short: String(raw.next_before_message_id_short ?? ""),
    voice_media_id: String(raw.voice_media_id ?? ""),
    voice_chunks: rawVoiceChunks.map((c: unknown) => toBytes(c)),
    voice_total_chunks: toNum(raw.voice_total_chunks),
    peers: rawPeers.map((p: Record<string, unknown>) => ({
      username: String(p.username ?? ""),
      display_name: String(p.display_name ?? ""),
      key_version: toNum(p.key_version),
      transparency_seq: toNum(p.transparency_seq),
      ed25519_pub_hex_short: String(p.ed25519_pub_hex_short ?? ""),
      x25519_pub_hex_short: String(p.x25519_pub_hex_short ?? ""),
      device_number: toNum(p.device_number),
      vault_version: toNum(p.vault_version),
      is_online: Boolean(p.is_online),
      last_seen_ms: toNum(p.last_seen_ms),
    })),
    messages: rawMsgs.map((m: Record<string, unknown>) => decodeMessageItem(m)),
  };
}

export function encodeWsProtoEvent(ev: ClientWireWsEvent): Uint8Array {
  const msg = ClientWireWsEventProtoType.create({
    event_type: ev.event_type,
    sender: ev.sender,
    recipient: ev.recipient,
    wire_bytes_len: ev.wire_bytes_len,
    timestamp_ms: ev.timestamp_ms,
  });
  return ClientWireWsEventProtoType.encode(msg).finish();
}

export function decodeWsProtoEvent(buf: ArrayBuffer): ClientWireWsEvent | null {
  try {
    const decoded = ClientWireWsEventProtoType.decode(new Uint8Array(buf));
    const raw = ClientWireWsEventProtoType.toObject(decoded, {
      defaults: true,
      longs: Number,
    }) as Record<string, unknown>;
    return {
      event_type: String(raw.event_type ?? ""),
      sender: String(raw.sender ?? ""),
      recipient: String(raw.recipient ?? ""),
      wire_bytes_len: toNum(raw.wire_bytes_len),
      timestamp_ms: toNum(raw.timestamp_ms),
    };
  } catch {
    return null;
  }
}

import {
  decodeClientWireResponse,
  encodeClientWireRequest,
} from "./proto/wireCodec";
import type { ClientWireRequest, ClientWireResponse } from "./proto/wireTypes";

export * from "./proto/wireTypes";
export {
  decodeClientWireResponse,
  decodeWsProtoEvent,
  encodeClientWireRequest,
  encodeWsProtoEvent,
} from "./proto/wireCodec";

export const VOICE_CHUNK_SIZE_BYTES = 32_768;

/** Размер одного E2EE-чанка медиа-вложения (фото, видео, документы, аудио). */
export const ATTACHMENT_CHUNK_SIZE_BYTES = 65_536;

/** Максимальный размер одного вложения (50 МБ). */
export const ATTACHMENT_MAX_BYTES = 50 * 1024 * 1024;

/**
 * Генерирует 16-байтный UUIDv7-совместимый идентификатор медиа (32 hex-символа)
 * с префиксом `timestamp_ms` (48 бит) и криптостойким случайным хвостом `crypto.getRandomValues`.
 */
export function generateVoiceMediaIdHex(): string {
  const bytes = new Uint8Array(16);
  crypto.getRandomValues(bytes);
  const nowMs = BigInt(Date.now());
  bytes[0] = Number((nowMs >> 40n) & 0xffn);
  bytes[1] = Number((nowMs >> 32n) & 0xffn);
  bytes[2] = Number((nowMs >> 24n) & 0xffn);
  bytes[3] = Number((nowMs >> 16n) & 0xffn);
  bytes[4] = Number((nowMs >> 8n) & 0xffn);
  bytes[5] = Number(nowMs & 0xffn);
  bytes[6] = (bytes[6] & 0x0f) | 0x70;
  bytes[8] = (bytes[8] & 0x3f) | 0x80;
  return Array.from(bytes, (b) => b.toString(16).padStart(2, "0")).join("");
}

export const generateMediaIdHex = generateVoiceMediaIdHex;

export async function callClientWireProtobuf(
  req: ClientWireRequest,
): Promise<ClientWireResponse> {
  const wirePayload = encodeClientWireRequest(req);
  const res = await fetch("/rpc/v1/client-wire", {
    method: "POST",
    headers: {
      "Content-Type": "application/x-protobuf",
      Accept: "application/x-protobuf",
    },
    body: wirePayload,
  });
  const arrayBuf = await res.arrayBuffer();
  return decodeClientWireResponse(new Uint8Array(arrayBuf));
}

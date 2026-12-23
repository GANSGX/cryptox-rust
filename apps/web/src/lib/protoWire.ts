import {
  decodeClientWireResponse,
  encodeClientWireRequest,
  failedResponse,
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

/** Событие `window`: сервер больше не признает сессию этой вкладки. */
export const SESSION_EXPIRED_EVENT = "cryptox:session-expired";

const REQUEST_TIMEOUT_MS = 30_000;

/** Вызов сервера. Не бросает исключений: любой сбой виден как `ok: false` с текстом ошибки. */
export async function callClientWireProtobuf(
  req: ClientWireRequest,
): Promise<ClientWireResponse> {
  try {
    const res = await fetch("/rpc/v1/client-wire", {
      method: "POST",
      headers: {
        "Content-Type": "application/x-protobuf",
        Accept: "application/x-protobuf",
      },
      body: encodeClientWireRequest(req) as BodyInit,
      signal: AbortSignal.timeout(REQUEST_TIMEOUT_MS),
    });
    if (res.status === 401) {
      window.dispatchEvent(new Event(SESSION_EXPIRED_EVENT));
    }
    // Ответ прокси или ограничителя размера приходит обычным текстом
    if (!res.headers.get("content-type")?.includes("application/x-protobuf")) {
      return failedResponse(`Сервер отклонил запрос (${res.status})`, res.status >= 500);
    }
    return decodeClientWireResponse(new Uint8Array(await res.arrayBuffer()));
  } catch {
    return failedResponse("Нет связи с сервером. Проверьте подключение", true);
  }
}

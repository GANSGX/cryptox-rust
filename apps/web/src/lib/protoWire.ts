import { ClientError, KeysOutdatedError } from "./errors";
import {
  decodeClientWireResponse,
  encodeClientWireRequest,
  failedResponse,
} from "./proto/wireCodec";
import type { ClientWireRequest, ClientWireResponse } from "./proto/wireTypes";
import { noteServerTime } from "./serverClock";

export * from "./proto/wireTypes";
export { decodeWsProtoEvent, encodeWsProtoEvent } from "./proto/wireCodec";

/** Событие `window`: сервер больше не признает сессию этой вкладки. */
export const SESSION_EXPIRED_EVENT = "cryptox:session-expired";

const REQUEST_TIMEOUT_MS = 30_000;
const MAX_ATTEMPTS = 4;
const RETRY_BASE_MS = 500;

/** Вызов сервера. Не бросает исключений: любой сбой виден как `ok: false` с текстом ошибки. */
export async function callClientWireProtobuf(
  req: ClientWireRequest,
): Promise<ClientWireResponse> {
  const sentAt = Date.now();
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
    const resp = decodeClientWireResponse(new Uint8Array(await res.arrayBuffer()));
    noteServerTime(resp.server_time_ms, sentAt, Date.now());
    return resp;
  } catch {
    return failedResponse("Нет связи с сервером. Проверьте подключение", true);
  }
}

/** Вызов сервера, который бросает `ClientError`, если операция не выполнена. */
export async function callServer(req: ClientWireRequest): Promise<ClientWireResponse> {
  const resp = await callClientWireProtobuf(req);
  if (resp.keys_outdated) throw new KeysOutdatedError(resp.error_message);
  if (!resp.ok) {
    throw new ClientError(resp.error_message || "Сервер отклонил запрос", resp.is_offline);
  }
  return resp;
}

/** При обрыве связи повторяет запрос. Только для операций, повтор которых ничего не меняет. */
export async function callServerReliably(req: ClientWireRequest): Promise<ClientWireResponse> {
  for (let attempt = 1; ; attempt += 1) {
    try {
      return await callServer(req);
    } catch (err) {
      const canRetry = err instanceof ClientError && err.isOffline && attempt < MAX_ATTEMPTS;
      if (!canRetry) throw err;
    }
    const delayMs = RETRY_BASE_MS * 2 ** (attempt - 1);
    await new Promise((resolve) => window.setTimeout(resolve, delayMs));
  }
}

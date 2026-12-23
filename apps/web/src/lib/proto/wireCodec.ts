import { decodeMessage, encodeMessage } from "./protoTable";
import { REQUEST_SCHEMA, RESPONSE_SCHEMA, WS_EVENT_SCHEMA } from "./wireSchema";
import type {
  ClientWireRequest,
  ClientWireResponse,
  ClientWireWsEvent,
} from "./wireTypes";

export function encodeClientWireRequest(req: ClientWireRequest): Uint8Array {
  return encodeMessage(REQUEST_SCHEMA, req);
}

export function decodeClientWireResponse(bytes: Uint8Array): ClientWireResponse {
  return {
    ...decodeMessage<ClientWireResponse>(RESPONSE_SCHEMA, bytes),
    is_offline: false,
  };
}

/** Ответ, который видит вызывающий код, если сервер не ответил. */
export function failedResponse(message: string, isOffline: boolean): ClientWireResponse {
  return {
    ...decodeClientWireResponse(new Uint8Array(0)),
    error_message: message,
    is_offline: isOffline,
  };
}

export function encodeWsProtoEvent(ev: ClientWireWsEvent): Uint8Array {
  return encodeMessage(WS_EVENT_SCHEMA, ev);
}

export function decodeWsProtoEvent(buf: ArrayBuffer): ClientWireWsEvent | null {
  try {
    return decodeMessage<ClientWireWsEvent>(WS_EVENT_SCHEMA, new Uint8Array(buf));
  } catch {
    return null;
  }
}

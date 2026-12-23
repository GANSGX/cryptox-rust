import { useCallback, useEffect, useRef } from "react";
import {
  callClientWireProtobuf,
  ClientWireOp,
  decodeWsProtoEvent,
  encodeWsProtoEvent,
  type ClientWireWsEvent,
} from "../../lib/protoWire";

const MIN_RECONNECT_MS = 1_000;
const MAX_RECONNECT_MS = 30_000;

/** Задержка растет с каждой неудачей. Случайная доля разводит клиентов после перезапуска сервера. */
function reconnectDelayMs(failures: number): number {
  const base = Math.min(MAX_RECONNECT_MS, MIN_RECONNECT_MS * 2 ** Math.min(failures, 5));
  return base * (0.5 + Math.random() / 2);
}

export interface RealtimeSocketHandlers {
  onEvent: (event: ClientWireWsEvent) => void;
  /** Связь восстановлена: события за время обрыва потеряны, данные надо перечитать. */
  onReconnected: () => void;
}

export function useRealtimeSocket(handlers: RealtimeSocketHandlers) {
  const handlersRef = useRef(handlers);
  handlersRef.current = handlers;
  const socketRef = useRef<WebSocket | null>(null);

  useEffect(() => {
    let isAlive = true;
    let reconnectTimer: number | undefined;
    let failures = 0;
    let wasConnected = false;

    const connect = () => {
      window.clearTimeout(reconnectTimer);
      const scheme = window.location.protocol === "https:" ? "wss:" : "ws:";
      const socket = new WebSocket(`${scheme}//${window.location.host}/ws`);
      socket.binaryType = "arraybuffer";
      socketRef.current = socket;

      socket.onopen = () => {
        failures = 0;
        if (wasConnected) handlersRef.current.onReconnected();
        wasConnected = true;
      };
      socket.onmessage = ({ data }) => {
        if (!isAlive || !(data instanceof ArrayBuffer)) return;
        const event = decodeWsProtoEvent(data);
        if (event) handlersRef.current.onEvent(event);
      };
      socket.onclose = () => {
        if (!isAlive) return;
        // Отказ в рукопожатии не виден из JS, поэтому истекшую сессию выявляет обычный запрос
        void callClientWireProtobuf({ op: ClientWireOp.GetState });
        reconnectTimer = window.setTimeout(connect, reconnectDelayMs(failures));
        failures += 1;
      };
    };

    const reconnectNow = () => {
      if (socketRef.current?.readyState === WebSocket.CLOSED) connect();
    };
    connect();
    window.addEventListener("online", reconnectNow);
    return () => {
      isAlive = false;
      window.clearTimeout(reconnectTimer);
      window.removeEventListener("online", reconnectNow);
      socketRef.current?.close();
    };
  }, []);

  const sendSignal = useCallback((eventType: string, recipient: string) => {
    const socket = socketRef.current;
    if (!recipient || socket?.readyState !== WebSocket.OPEN) return;
    const frame = encodeWsProtoEvent({
      event_type: eventType,
      sender: "",
      recipient,
      wire_bytes_len: 0,
      timestamp_ms: Date.now(),
    });
    socket.send(frame as Uint8Array<ArrayBuffer>);
  }, []);

  return sendSignal;
}

import {
  callClientWireProtobuf,
  ClientWireOp,
  type ClientWireRequest,
  type ClientWireResponse,
  type SealedDelivery,
} from "../protoWire";
import { loadDeviceState, saveDeviceState } from "./deviceStore";
import init, { E2eeDevice, KeyPackageBytes } from "./pkg/cryptox_e2ee_wasm";
import wasmUrl from "./pkg/cryptox_e2ee_wasm_bg.wasm?url";

const DEVICE_ID_BYTES = 16;
const ONE_TIME_PACKAGES = 50;
const REFILL_BELOW = 15;

/** Первый байт конверта: что внутри. */
const KIND_WELCOME = 1;
const KIND_MESSAGE = 2;

export interface DeviceAddress {
  username: string;
  deviceId: Uint8Array;
}

export interface SealedChat {
  chatId: Uint8Array;
  peer: string;
  /** Устройства, которым уходит каждое сообщение. */
  recipients: DeviceAddress[];
}

export type SealedEvent =
  | { kind: "invited"; chatId: Uint8Array; from: string }
  | { kind: "message"; chatId: Uint8Array; from: string; plaintext: string; sentAt: number }
  | { kind: "rejected"; from: string; reason: string };

let wasmReady: Promise<unknown> | null = null;

/**
 * Дает операции исключительный доступ к устройству и сохраняет его новое состояние до того,
 * как результат увидит вызывающий код. Блокировка общая для всех вкладок: иначе две вкладки
 * зашифровали бы разные сообщения одним ключом.
 */
async function withDevice<T>(username: string, work: (device: E2eeDevice) => T): Promise<T> {
  wasmReady ??= init({ module_or_path: wasmUrl });
  await wasmReady;
  return navigator.locks.request(`cryptox-e2ee:${username}`, async () => {
    const state = await loadDeviceState(username);
    const device = state
      ? E2eeDevice.import_state(state)
      : E2eeDevice.create(username, crypto.getRandomValues(new Uint8Array(DEVICE_ID_BYTES)));
    try {
      const result = work(device);
      await saveDeviceState(username, device.export_state());
      return result;
    } finally {
      device.free();
    }
  });
}

async function call(req: ClientWireRequest): Promise<ClientWireResponse> {
  const resp = await callClientWireProtobuf(req);
  if (!resp.ok) throw new Error(resp.error_message);
  return resp;
}

/** Конверт: вид, длина идентификатора чата, идентификатор, содержимое. */
function pack(kind: number, chatId: Uint8Array, body: Uint8Array): Uint8Array {
  const out = new Uint8Array(2 + chatId.length + body.length);
  out.set([kind, chatId.length]);
  out.set(chatId, 2);
  out.set(body, 2 + chatId.length);
  return out;
}

function unpack(payload: Uint8Array) {
  const bodyStart = 2 + (payload[1] ?? 0);
  return {
    kind: payload[0],
    chatId: payload.slice(2, bodyStart),
    body: payload.slice(bodyStart),
  };
}

function addressed(to: DeviceAddress[], payload: Uint8Array): SealedDelivery[] {
  return to.map(({ username, deviceId }) => ({
    recipient_username: username,
    recipient_device_id: deviceId,
    payload,
  }));
}

/** Регистрирует устройство на сервере и пополняет запас одноразовых пакетов ключей. */
export async function publishDevice(username: string): Promise<Uint8Array> {
  const deviceId = await withDevice(username, (device) => device.device_id());
  const request = {
    op: ClientWireOp.PublishKeyPackages,
    caller_username: username,
    device_id: deviceId,
  };
  const published = await call(request);
  if (published.is_device_known && published.key_packages_left >= REFILL_BELOW) return deviceId;
  const batch = await withDevice(username, (device) =>
    device.create_key_packages(
      ONE_TIME_PACKAGES - published.key_packages_left,
      !published.is_device_known,
    ),
  );
  await call({
    ...request,
    key_packages: batch.one_time.map((p) => p.bytes),
    last_resort_key_package: batch.last_resort,
  });
  return deviceId;
}

/** Создает чат и рассылает приглашения всем устройствам собеседника. */
export async function startSealedChat(username: string, peer: string): Promise<SealedChat> {
  const claimed = await call({
    op: ClientWireOp.ClaimKeyPackages,
    caller_username: username,
    peer_username: peer,
  });
  const recipients = claimed.device_key_packages.map((p) => ({
    username: peer,
    deviceId: p.device_id,
  }));
  const chat = await withDevice(username, (device) =>
    device.start_chat(
      peer,
      claimed.device_key_packages.map((p) => new KeyPackageBytes(p.key_package)),
    ),
  );
  await call({
    op: ClientWireOp.SendSealed,
    caller_username: username,
    sealed_deliveries: addressed(recipients, pack(KIND_WELCOME, chat.chat_id, chat.welcome)),
  });
  return { chatId: chat.chat_id, peer, recipients };
}

export async function sendSealed(username: string, chat: SealedChat, text: string): Promise<void> {
  const ciphertext = await withDevice(username, (device) =>
    device.encrypt(chat.chatId, new TextEncoder().encode(text)),
  );
  await call({
    op: ClientWireOp.SendSealed,
    caller_username: username,
    sealed_deliveries: addressed(chat.recipients, pack(KIND_MESSAGE, chat.chatId, ciphertext)),
  });
}

function openItem(
  device: E2eeDevice,
  from: string,
  sentAt: number,
  payload: Uint8Array,
): SealedEvent {
  const { kind, chatId, body } = unpack(payload);
  try {
    if (kind === KIND_WELCOME) {
      return { kind: "invited", chatId: device.join_chat(from, body), from };
    }
    const opened = device.decrypt(chatId, body);
    if (opened.sender_username !== from) {
      return { kind: "rejected", from, reason: "отправитель не совпал с подписью" };
    }
    const plaintext = new TextDecoder().decode(opened.plaintext);
    return { kind: "message", chatId, from, plaintext, sentAt };
  } catch (err) {
    return { kind: "rejected", from, reason: String(err) };
  }
}

/**
 * Забирает и расшифровывает конверты. Второй раз конверт не расшифровать, поэтому `onEvents`
 * получает события до подтверждения серверу.
 * TODO: при переносе чата писать события в одной транзакции с состоянием устройства, иначе
 * закрытие вкладки между этими шагами потеряет сообщение.
 */
export function receiveSealed(
  username: string,
  onEvents: (events: SealedEvent[]) => Promise<void>,
): Promise<void> {
  // Ящик разбирает одна вкладка за раз: второй раз тот же конверт уже не открыть
  return navigator.locks.request(`cryptox-e2ee-inbox:${username}`, () =>
    drainMailbox(username, onEvents),
  );
}

async function drainMailbox(
  username: string,
  onEvents: (events: SealedEvent[]) => Promise<void>,
): Promise<void> {
  const deviceId = await withDevice(username, (device) => device.device_id());
  let acknowledged = 0;
  for (;;) {
    const page = await call({
      op: ClientWireOp.FetchSealed,
      caller_username: username,
      device_id: deviceId,
      acknowledged_sequence: acknowledged,
    });
    const last = page.sealed_items.at(-1);
    if (!last) return;
    const events = await withDevice(username, (device) =>
      page.sealed_items.map((item) =>
        openItem(device, item.sender_username, item.timestamp_ms, item.payload),
      ),
    );
    await onEvents(events);
    acknowledged = last.sequence;
  }
}

export function safetyCode(username: string, chatId: Uint8Array): Promise<string> {
  return withDevice(username, (device) => device.safety_code(chatId));
}

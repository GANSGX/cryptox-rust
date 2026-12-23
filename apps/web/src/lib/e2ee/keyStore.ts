import { decodeMessage, encodeMessage, type MessageSchema } from "../proto/protoTable";

/**
 * Хранит ключи аккаунта в IndexedDB, чтобы не спрашивать пароль при каждом открытии.
 * Они зашифрованы ключом, который браузер не отдает даже коду страницы: копия файлов
 * профиля без самого браузера бесполезна.
 */
const DB_NAME = "cryptox-keys";
const STORE = "accounts";
const IV_BYTES = 12;

const DEVICE_STATE_SCHEMA: MessageSchema = {
  master_secret: { tag: 1, type: "bytes" },
  public_keys: { tag: 2, type: "bytes" },
  private_data: { tag: 3, type: "bytes" },
  previous_masters: { tag: 4, type: "bytes" },
};

export interface DeviceState {
  master_secret: Uint8Array;
  /** Ключи всех версий. */
  public_keys: Uint8Array;
  previous_masters: Uint8Array;
  /** Копия личных данных: сервер не сможет незаметно вернуть старую версию. */
  private_data: Uint8Array;
}

interface SealedRecord {
  key: CryptoKey;
  iv: Uint8Array<ArrayBuffer>;
  sealed: ArrayBuffer;
}

function settled<T>(request: IDBRequest<T>): Promise<T> {
  return new Promise((resolve, reject) => {
    request.onsuccess = () => resolve(request.result);
    request.onerror = () => reject(request.error);
  });
}

function openDb(): Promise<IDBDatabase> {
  const request = indexedDB.open(DB_NAME, 1);
  request.onupgradeneeded = () => request.result.createObjectStore(STORE);
  return settled(request);
}

async function change(work: (store: IDBObjectStore) => void): Promise<void> {
  const db = await openDb();
  try {
    const tx = db.transaction(STORE, "readwrite");
    work(tx.objectStore(STORE));
    await new Promise<void>((resolve, reject) => {
      tx.oncomplete = () => resolve();
      tx.onerror = () => reject(tx.error);
      tx.onabort = () => reject(tx.error);
    });
  } finally {
    db.close();
  }
}

const boundTo = (username: string) => new TextEncoder().encode(username);

/** Ключи с этого устройства или `null`, если нужен вход по паролю. */
export async function loadDeviceState(username: string): Promise<DeviceState | null> {
  try {
    const db = await openDb();
    let record: SealedRecord | undefined;
    try {
      record = await settled(db.transaction(STORE).objectStore(STORE).get(username));
    } finally {
      db.close();
    }
    if (!record) return null;
    const state = await crypto.subtle.decrypt(
      { name: "AES-GCM", iv: record.iv, additionalData: boundTo(username) },
      record.key,
      record.sealed,
    );
    return decodeMessage<DeviceState>(DEVICE_STATE_SCHEMA, new Uint8Array(state));
  } catch {
    return null;
  }
}

/** Сохраняет ключи и убирает ключи прежних аккаунтов: сессия в браузере одна. */
export async function saveDeviceState(username: string, state: DeviceState): Promise<void> {
  const key = await crypto.subtle.generateKey({ name: "AES-GCM", length: 256 }, false, [
    "encrypt",
    "decrypt",
  ]);
  const iv = crypto.getRandomValues(new Uint8Array(IV_BYTES));
  const sealed = await crypto.subtle.encrypt(
    { name: "AES-GCM", iv, additionalData: boundTo(username) },
    key,
    encodeMessage(DEVICE_STATE_SCHEMA, state) as BufferSource,
  );
  await change((store) => {
    store.clear();
    store.put({ key, iv, sealed } satisfies SealedRecord, username);
  });
}

/** Стирает ключи с устройства. Без имени стираются ключи всех аккаунтов. */
export async function wipeDeviceState(username?: string): Promise<void> {
  try {
    await change((store) => {
      if (username) store.delete(username);
      else store.clear();
    });
  } catch {
    // Хранилище недоступно, значит, и ключей в нем нет
  }
}

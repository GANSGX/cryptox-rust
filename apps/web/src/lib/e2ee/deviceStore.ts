/**
 * Хранит состояние устройства в IndexedDB. Состояние зашифровано ключом, который браузер
 * не отдает даже коду страницы: копия файлов профиля без самого браузера бесполезна.
 */
const DB_NAME = "cryptox-e2ee";
const STORE = "devices";
const IV_BYTES = 12;

interface DeviceRecord {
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

async function readRecord(username: string): Promise<DeviceRecord | undefined> {
  const db = await openDb();
  try {
    return await settled(db.transaction(STORE).objectStore(STORE).get(username));
  } finally {
    db.close();
  }
}

async function writeRecord(username: string, record: DeviceRecord): Promise<void> {
  const db = await openDb();
  try {
    // strict: запись должна дойти до диска раньше, чем сообщение уйдет в сеть
    const tx = db.transaction(STORE, "readwrite", { durability: "strict" });
    tx.objectStore(STORE).put(record, username);
    await new Promise<void>((resolve, reject) => {
      tx.oncomplete = () => resolve();
      tx.onerror = () => reject(tx.error);
      tx.onabort = () => reject(tx.error);
    });
  } finally {
    db.close();
  }
}

export async function loadDeviceState(username: string): Promise<Uint8Array | null> {
  const record = await readRecord(username);
  if (!record) return null;
  const state = await crypto.subtle.decrypt(
    { name: "AES-GCM", iv: record.iv, additionalData: new TextEncoder().encode(username) },
    record.key,
    record.sealed,
  );
  return new Uint8Array(state);
}

export async function saveDeviceState(username: string, state: Uint8Array): Promise<void> {
  const known = await readRecord(username);
  const key =
    known?.key ??
    (await crypto.subtle.generateKey({ name: "AES-GCM", length: 256 }, false, [
      "encrypt",
      "decrypt",
    ]));
  const iv = crypto.getRandomValues(new Uint8Array(IV_BYTES));
  const sealed = await crypto.subtle.encrypt(
    { name: "AES-GCM", iv, additionalData: new TextEncoder().encode(username) },
    key,
    state as BufferSource,
  );
  await writeRecord(username, { key, iv, sealed });
}

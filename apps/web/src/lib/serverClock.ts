/** Разница между часами сервера и устройства. */
let offsetMs = 0;
let lastMessageMs = 0;

/** Уточняет часы по ответу сервера. Время ответа считается серединой запроса. */
export function noteServerTime(serverMs: number, sentAt: number, receivedAt: number): void {
  if (serverMs > 0) offsetMs = serverMs - (sentAt + receivedAt) / 2;
}

export function serverNow(): number {
  return Math.round(Date.now() + offsetMs);
}

/** Время нового сообщения. Растет с каждым вызовом, иначе порядок двух быстрых сообщений случаен. */
export function nextMessageTime(): number {
  lastMessageMs = Math.max(serverNow(), lastMessageMs + 1);
  return lastMessageMs;
}

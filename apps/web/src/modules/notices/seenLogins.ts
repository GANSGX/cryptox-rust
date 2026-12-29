/** Какие входы на этом устройстве уже видели. Номера случайные и о человеке ничего не говорят. */
const STORAGE_KEY = "cryptox_seen_logins";
const MAX_SEEN = 200;

export function readSeen(): string[] {
  try {
    const saved: unknown = JSON.parse(localStorage.getItem(STORAGE_KEY) ?? "[]");
    return Array.isArray(saved) ? saved.filter((id) => typeof id === "string") : [];
  } catch {
    return [];
  }
}

/** Добавляет номера и возвращает новый список. Если добавить нечего, возвращает прежний. */
export function addSeen(seen: string[], ids: string[]): string[] {
  const added = ids.filter((id) => !seen.includes(id));
  if (added.length === 0) return seen;
  const next = [...seen, ...added].slice(-MAX_SEEN);
  try {
    localStorage.setItem(STORAGE_KEY, JSON.stringify(next));
  } catch {
    // Хранилище закрыто: до перезагрузки список помнит сама страница
  }
  return next;
}

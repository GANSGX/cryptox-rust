import { fetchHistory } from "./chatApi";
import type { ClientDecryptedMessageItem } from "./protoWire";

const PAGE_SIZE = 100;

export interface DateRange {
  fromMs: number;
  toMs: number;
}

export interface ChatSearch {
  peer: string;
  text: string;
  range: DateRange | null;
  /** Искать только среди сообщений старше этого. */
  before: string;
  limit: number;
  /** Запрос уже не нужен: пользователь ввел другой или закрыл чат. */
  isStale: () => boolean;
}

export interface SearchPage {
  messages: ClientDecryptedMessageItem[];
  /** Откуда продолжить, пусто: найдено все. */
  nextBefore: string;
}

/** Просмотренная часть истории, от новых сообщений к старым. */
interface ScannedHistory {
  messages: ClientDecryptedMessageItem[];
  olderCursor: string;
  isComplete: boolean;
  /** Загрузка следующей страницы, общая для одновременных поисков. */
  loading?: Promise<void>;
}

const scanned = new Map<string, ScannedHistory>();

export function matchesSearch(
  message: ClientDecryptedMessageItem,
  text: string,
  range: DateRange | null,
): boolean {
  const query = text.trim().toLowerCase();
  const isInRange =
    !range || (message.timestamp_ms >= range.fromMs && message.timestamp_ms <= range.toMs);
  if (!isInRange || message.is_undecryptable) return false;
  const content = `${message.decrypted_text}\n${message.attachment_file_name ?? ""}`;
  return content.toLowerCase().includes(query);
}

/** Переписка изменилась: следующий поиск прочитает ее заново. */
export function forgetScanned(peer: string): void {
  scanned.delete(peer);
}

async function loadOlder(peer: string, history: ScannedHistory, range: DateRange | null) {
  const page = await fetchHistory(peer, {
    before: history.olderCursor,
    limit: PAGE_SIZE,
    fromMs: range?.fromMs,
    toMs: range?.toMs,
  });
  history.messages.push(...page.messages.toReversed());
  history.olderCursor = page.olderCursor;
  history.isComplete = !page.olderCursor;
}

function scanOlder(peer: string, history: ScannedHistory, range: DateRange | null) {
  history.loading ??= loadOlder(peer, history, range).finally(() => {
    history.loading = undefined;
  });
  return history.loading;
}

/**
 * Поиск на устройстве: сервер не видит ни запроса, ни переписки. История читается с конца,
 * прочитанное остается в памяти, поэтому следующие буквы запроса ищутся сразу.
 */
export async function searchChat(search: ChatSearch): Promise<SearchPage> {
  const { peer, text, range, before, limit, isStale } = search;
  const fresh = (): ScannedHistory => ({ messages: [], olderCursor: "", isComplete: false });
  // Период сервер отбирает сам, запоминать такую выборку незачем
  const history = (range ? undefined : scanned.get(peer)) ?? fresh();
  if (range) history.olderCursor = before;
  else scanned.set(peer, history);

  const found: ClientDecryptedMessageItem[] = [];
  for (let index = 0; !isStale(); index += 1) {
    if (index >= history.messages.length) {
      if (history.isComplete) return { messages: found, nextBefore: "" };
      await scanOlder(peer, history, range);
      index -= 1;
      continue;
    }
    const message = history.messages[index];
    const isCandidate = !before || message.message_id < before;
    if (!isCandidate || !matchesSearch(message, text, range)) continue;
    found.push(message);
    if (found.length === limit) return { messages: found, nextBefore: message.message_id };
  }
  return { messages: found, nextBefore: "" };
}

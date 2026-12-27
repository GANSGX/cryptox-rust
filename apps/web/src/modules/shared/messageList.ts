import type { ClientDecryptedMessageItem } from "../../lib/protoWire";
import { sameBytes } from "../../lib/bytes";
import { serverNow } from "../../lib/serverClock";
import { formatMessageSummaryLabel } from "./chatFormatters";

const PENDING_PREFIX = "opt-";
let pendingCounter = 0;

/** Сообщение уже видно в ленте, но сервер его еще не подтвердил. */
export function isPendingId(id: string): boolean {
  return id.startsWith(PENDING_PREFIX);
}

const isPending = (m: ClientDecryptedMessageItem) => isPendingId(m.message_id);

export function replyFields(reply: ClientDecryptedMessageItem | null) {
  return {
    reply_to_message_id: reply?.message_id ?? "",
    reply_to_sender: reply?.sender_username ?? "",
    reply_to_text: reply ? formatMessageSummaryLabel(reply) : "",
  };
}

export function createPendingMessage(
  sender: string,
  reply: ClientDecryptedMessageItem | null,
  content: Partial<ClientDecryptedMessageItem>,
): ClientDecryptedMessageItem {
  const nowMs = serverNow();
  pendingCounter += 1;
  return {
    sender_username: sender,
    message_id: `${PENDING_PREFIX}${nowMs}-${pendingCounter}`,
    timestamp_ms: nowMs,
    is_read_by_peer: false,
    decrypted_text: "",
    is_edited: false,
    ...replyFields(reply),
    ...content,
  };
}

function hasSameContent(
  a: ClientDecryptedMessageItem,
  b: ClientDecryptedMessageItem,
): boolean {
  return (
    a.decrypted_text === b.decrypted_text &&
    (a.voice_media_id ?? "") === (b.voice_media_id ?? "") &&
    (a.attachment_media_id ?? "") === (b.attachment_media_id ?? "")
  );
}

/** Прежний объект сохраняется, если сообщение не менялось: лента его не перерисует. */
function reuseUnchanged(
  previous: ClientDecryptedMessageItem | undefined,
  next: ClientDecryptedMessageItem,
): ClientDecryptedMessageItem {
  const isSame =
    previous !== undefined &&
    previous.decrypted_text === next.decrypted_text &&
    sameBytes(previous.envelope, next.envelope) &&
    previous.is_read_by_peer === next.is_read_by_peer;
  return isSame ? previous : next;
}

export interface FreshPages {
  messages: ClientDecryptedMessageItem[];
  /** Курсор более старой части истории, пустой: старше ничего нет. */
  olderCursor: string;
}

/** Накладывает свежий конец истории на показанную ленту. */
export function mergeFreshPages(
  shown: ClientDecryptedMessageItem[],
  fresh: FreshPages,
  me: string,
  confirmedIds: { has(id: string): boolean },
): { messages: ClientDecryptedMessageItem[]; keptOlder: boolean } {
  const sent = shown.filter((m) => !isPending(m));
  const known = new Map(sent.map((m) => [m.message_id, m]));

  // За время обрыва могло прийти больше страницы: тогда старую часть нельзя склеить без пропуска
  const newestShown = sent.at(-1)?.message_id ?? "";
  const oldestFresh = fresh.messages[0]?.message_id ?? "";
  const hasGap = Boolean(oldestFresh) && newestShown < oldestFresh;
  const older =
    fresh.olderCursor && !hasGap
      ? sent.filter((m) => m.message_id < fresh.olderCursor)
      : [];

  const justArrived = fresh.messages.filter(
    (m) => m.sender_username === me && !known.has(m.message_id),
  );
  const pending = shown.filter((m) => {
    if (!isPending(m) || confirmedIds.has(m.message_id)) return false;
    const match = justArrived.findIndex((a) => hasSameContent(a, m));
    if (match < 0) return true;
    justArrived.splice(match, 1);
    return false;
  });

  const peerHasRead = fresh.messages.some(
    (m) => m.sender_username === me && m.is_read_by_peer,
  );
  const olderWithReceipts = older.map((m) =>
    peerHasRead && m.sender_username === me && !m.is_read_by_peer
      ? { ...m, is_read_by_peer: true }
      : m,
  );
  return {
    messages: [
      ...olderWithReceipts,
      ...fresh.messages.map((m) => reuseUnchanged(known.get(m.message_id), m)),
      ...pending,
    ],
    keptOlder: older.length > 0,
  };
}

export function prependOlder(
  shown: ClientDecryptedMessageItem[],
  older: ClientDecryptedMessageItem[],
): ClientDecryptedMessageItem[] {
  const known = new Set(shown.map((m) => m.message_id));
  return [...older.filter((m) => !known.has(m.message_id)), ...shown];
}

import type { ClientDirectoryPeer } from "../../lib/protoWire";
import { SAVED_MESSAGES_TITLE } from "../shared/chatFormatters";

export type PeersByName = Record<string, ClientDirectoryPeer>;

/** «Избранное» до первой записи: сервер о нём ещё не знает. */
export function emptySavedChat(username: string): ClientDirectoryPeer {
  return {
    username,
    display_name: SAVED_MESSAGES_TITLE,
    is_online: false,
    last_seen_ms: 0,
    unread_count: 0,
  };
}

/** Чат с самим собой называется иначе, чем самого человека видят другие. */
export function withSavedTitle(chat: ClientDirectoryPeer, me: string): ClientDirectoryPeer {
  return chat.username === me ? { ...chat, display_name: SAVED_MESSAGES_TITLE } : chat;
}

/** Начинается ли имя, фамилия или @имя с набранного. */
export function matchesChat(chat: ClientDirectoryPeer, query: string): boolean {
  const wanted = query.trim().replace(/^@/, "").toLowerCase();
  const name = chat.display_name.toLowerCase();
  return [chat.username, name, ...name.split(/\s+/)].some((part) => part.startsWith(wanted));
}

export function lastActivityMs(peer: ClientDirectoryPeer): number {
  return peer.last_message?.timestamp_ms ?? 0;
}

/** Ставит служебный чат по времени: ниже закреплённых и тех, где писали позже. */
export function insertServiceChat(
  chats: ClientDirectoryPeer[],
  service: { chat: ClientDirectoryPeer; timeMs: number },
  pinnedNames: readonly string[],
): ClientDirectoryPeer[] {
  const isBelow = (chat: ClientDirectoryPeer) =>
    !pinnedNames.includes(chat.username) && lastActivityMs(chat) < service.timeMs;
  const found = chats.findIndex(isBelow);
  const place = found < 0 ? chats.length : found;
  return [...chats.slice(0, place), service.chat, ...chats.slice(place)];
}

/** Сначала закреплённые в своём порядке, за ними остальные от новых к старым. */
export function orderChats(
  chats: ClientDirectoryPeer[],
  pinnedNames: readonly string[],
): ClientDirectoryPeer[] {
  const rank = new Map(pinnedNames.map((name, index) => [name, index]));
  const rankOf = (chat: ClientDirectoryPeer) => rank.get(chat.username) ?? pinnedNames.length;
  return [...chats].sort(
    (a, b) => rankOf(a) - rankOf(b) || lastActivityMs(b) - lastActivityMs(a),
  );
}

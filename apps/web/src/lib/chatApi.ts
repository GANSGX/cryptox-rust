import type { MessageContent } from "./e2ee/messagePayload";
import type { PinnedChats } from "./e2ee/pinnedChats";
import { currentSession } from "./e2ee/secureSession";
import { ClientError, KeysOutdatedError } from "./errors";
import {
  ClientWireOp,
  type ClientDecryptedMessageItem,
  type ClientDirectoryPeer,
  type ClientWireOpCode,
  type WireDirectoryPeer,
} from "./protoWire";

export interface HistoryQuery {
  /** Только сообщения строго до этого. */
  before?: string;
  limit?: number;
  fromMs?: number;
  toMs?: number;
}

export interface HistoryPage {
  messages: ClientDecryptedMessageItem[];
  /** Курсор более старой части, пустой: старше ничего нет. */
  olderCursor: string;
}

/** Расшифрованная страница истории, от старых сообщений к новым. */
export async function fetchHistory(peer: string, query: HistoryQuery): Promise<HistoryPage> {
  const session = currentSession();
  const [chat, resp] = await Promise.all([
    session.chat(peer),
    session.call({
      op: ClientWireOp.FetchChatHistory,
      peer_username: peer,
      before_message_id: query.before,
      limit: query.limit,
      date_from_ms: query.fromMs,
      date_to_ms: query.toMs,
    }),
  ]);
  return {
    messages: await chat.open(resp.messages),
    olderCursor: resp.has_more ? resp.next_before_message_id : "",
  };
}

/**
 * Шифрует и отправляет. Если у собеседника сменились ключи, шифрует заново на новые.
 * Возвращает номер сообщения.
 */
async function deliver(
  op: ClientWireOpCode,
  peer: string,
  content: MessageContent,
  replaces?: Uint8Array,
): Promise<string> {
  const session = currentSession();
  const chat = await session.chat(peer);
  const attempt = async () => {
    const envelope = await chat.seal(content, replaces);
    const req = { op, peer_username: peer, envelope };
    // Повтор отправки безопасен: сервер узнает тот же номер. Правку он принимает один раз
    await (replaces ? session.call(req) : session.callReliably(req));
    return chat.idOf(envelope);
  };
  try {
    return await attempt();
  } catch (err) {
    if (!(err instanceof KeysOutdatedError)) throw err;
    await chat.loadKeys();
    return attempt();
  }
}

export function sendMessage(peer: string, content: MessageContent): Promise<string> {
  return deliver(ClientWireOp.SendChatMessage, peer, content);
}

/** Заменяет текст. Ответ, голосовое и файл внутри сообщения сохраняются. */
export async function editMessage(
  peer: string,
  message: ClientDecryptedMessageItem,
  text: string,
): Promise<void> {
  if (!message.envelope) throw new ClientError("Сообщение еще отправляется");
  const content = { ...message, decrypted_text: text };
  await deliver(ClientWireOp.EditChatMessage, peer, content, message.envelope);
}

export async function deleteMessage(
  peer: string,
  messageId: string,
  forEveryone: boolean,
): Promise<void> {
  await currentSession().call({
    op: ClientWireOp.DeleteChatMessage,
    peer_username: peer,
    target_message_id: messageId,
    delete_for_everyone: forEveryone,
  });
}

export async function markChatRead(peer: string): Promise<void> {
  await currentSession().call({ op: ClientWireOp.MarkChatRead, peer_username: peer });
}

function plainCard(card: WireDirectoryPeer): ClientDirectoryPeer {
  const { username, display_name, is_online, last_seen_ms, unread_count } = card;
  return { username, display_name, is_online, last_seen_ms, unread_count };
}

/** Чат с подмененными ключами остается в списке, но без текста последнего сообщения. */
async function openCard(card: WireDirectoryPeer): Promise<ClientDirectoryPeer> {
  if (!card.last_message) return plainCard(card);
  try {
    const chat = await currentSession().chatFromCard(card);
    const [last_message] = await chat.open([card.last_message]);
    return { ...plainCard(card), last_message };
  } catch {
    return plainCard(card);
  }
}

let ownName: Promise<string> | undefined;

/** Имя, под которым человека знают другие. */
export function fetchOwnName(): Promise<string> {
  const session = currentSession();
  ownName ??= session.call({ op: ClientWireOp.GetState }).then((resp) => resp.display_name);
  return ownName.catch(() => {
    ownName = undefined;
    return session.username;
  });
}

export function pinnedChats(): PinnedChats {
  return currentSession().pins.pinnedChats;
}

/** Закрепления и запомненные ключи с других устройств. Без `version` перечитывает всегда. */
export async function syncPrivateData(version?: number): Promise<void> {
  const { pins } = currentSession();
  // Не вышло сейчас: данные придут со следующим изменением или при следующем соединении
  await (version === undefined ? pins.reload() : pins.noteSaved(version)).catch(() => undefined);
}

let hasListedKeys = false;

/**
 * Чаты пользователя с расшифрованным последним сообщением. Ключи запрашиваются только в первый
 * раз: дальше они уже открыты, а новые загружаются по одному.
 */
export async function fetchChats(): Promise<ClientDirectoryPeer[]> {
  const resp = await currentSession().call({
    op: ClientWireOp.SearchDirectory,
    include_keys: !hasListedKeys,
  });
  const chats = await Promise.all(resp.peers.map(openCard));
  hasListedKeys = true;
  return chats;
}

export async function searchPeople(query: string): Promise<ClientDirectoryPeer[]> {
  const resp = await currentSession().call({
    op: ClientWireOp.SearchDirectory,
    search_query: query,
  });
  return resp.peers.map(plainCard);
}

export type { MessageContent };

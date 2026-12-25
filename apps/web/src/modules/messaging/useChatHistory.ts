import { useCallback, useRef, useState } from "react";
import { fetchHistory, type HistoryPage } from "../../lib/chatApi";
import { errorText } from "../../lib/errors";
import type { ClientDecryptedMessageItem } from "../../lib/protoWire";
import { isPendingId, mergeFreshPages, prependOlder } from "./messageList";

const PAGE_SIZE = 60;
/** Наибольшая страница, которую отдает сервер. */
const MAX_PAGE_SIZE = 100;
/** Предел перехода к старому сообщению: 10 000 сообщений назад. */
const MAX_PAGES = 100;

const EMPTY: ClientDecryptedMessageItem[] = [];

interface ChatFeed {
  peer: string;
  messages: ClientDecryptedMessageItem[];
  olderCursor: string;
}

export function useChatHistory(
  activeUsername: string,
  selectedPeer: string,
  onError: (message: string) => void,
) {
  const [feed, setFeed] = useState<ChatFeed>({ peer: "", messages: EMPTY, olderCursor: "" });
  const isCurrent = feed.peer === selectedPeer;
  const messages = isCurrent ? feed.messages : EMPTY;

  const peerRef = useRef(selectedPeer);
  const feedRef = useRef(feed);
  const requestSeqRef = useRef(0);
  const appliedSeqRef = useRef(0);
  const isLoadingOlderRef = useRef(false);
  /** Временные номера принятых сообщений и настоящие, которые им дал отправитель. */
  const sentIdsRef = useRef(new Map<string, string>());
  peerRef.current = selectedPeer;
  feedRef.current = feed;

  /** Меняет ленту, только если чат все еще открыт. */
  const updateFeed = useCallback(
    (peer: string, change: (current: ChatFeed) => ChatFeed) => {
      if (peer !== peerRef.current) return;
      setFeed((prev) =>
        change(prev.peer === peer ? prev : { peer, messages: EMPTY, olderCursor: "" }),
      );
    },
    [],
  );

  /** Страница истории или `null`, если она не загрузилась: об этом человек уже предупрежден. */
  const fetchPage = useCallback(
    async (peer: string, before: string, limit: number): Promise<HistoryPage | null> => {
      try {
        return await fetchHistory(peer, { before, limit });
      } catch (err) {
        if (peer === peerRef.current) onError(errorText(err, "Не удалось загрузить сообщения"));
        return null;
      }
    },
    [onError],
  );

  /**
   * Перечитывает конец истории. С `wholeFeed` перечитывается вся показанная часть:
   * так видны правки и удаления старых сообщений.
   */
  const loadLatest = useCallback(
    async (peer: string, wholeFeed = false): Promise<ClientDecryptedMessageItem | null> => {
      if (!peer) return null;
      requestSeqRef.current += 1;
      const seq = requestSeqRef.current;
      const shown = feedRef.current.peer === peer ? feedRef.current.messages : EMPTY;
      const oldestShown = shown.find((m) => !isPendingId(m.message_id));

      let collected = EMPTY;
      let cursor = "";
      for (let page = 0; page < MAX_PAGES; page += 1) {
        const loaded = await fetchPage(peer, cursor, wholeFeed ? MAX_PAGE_SIZE : PAGE_SIZE);
        if (!loaded) return null;
        collected = [...loaded.messages, ...collected];
        cursor = loaded.olderCursor;
        const isCovered = !oldestShown || cursor <= oldestShown.message_id;
        if (!cursor || !wholeFeed || isCovered) break;
      }
      // Медленный старый ответ не должен затереть более новый
      if (peer !== peerRef.current || seq < appliedSeqRef.current) return null;
      appliedSeqRef.current = seq;

      updateFeed(peer, (current) => {
        const merged = mergeFreshPages(
          current.messages,
          { messages: collected, olderCursor: cursor },
          activeUsername,
          sentIdsRef.current,
        );
        return {
          peer,
          messages: merged.messages,
          olderCursor: merged.keptOlder ? current.olderCursor : cursor,
        };
      });
      return collected.at(-1) ?? null;
    },
    [activeUsername, fetchPage, updateFeed],
  );

  /** Догружает старые страницы: одну либо все до сообщения `untilId`. */
  const loadOlder = useCallback(
    async (untilId = ""): Promise<void> => {
      const { peer, olderCursor } = feedRef.current;
      if (!olderCursor || peer !== peerRef.current || isLoadingOlderRef.current) return;
      isLoadingOlderRef.current = true;
      try {
        let collected = EMPTY;
        let cursor = olderCursor;
        for (let page = 0; page < MAX_PAGES; page += 1) {
          const loaded = await fetchPage(peer, cursor, untilId ? MAX_PAGE_SIZE : PAGE_SIZE);
          if (!loaded) break;
          collected = [...loaded.messages, ...collected];
          cursor = loaded.olderCursor;
          if (!cursor || !untilId || cursor <= untilId) break;
        }
        updateFeed(peer, (current) => ({
          peer,
          messages: prependOlder(current.messages, collected),
          olderCursor: cursor,
        }));
      } finally {
        isLoadingOlderRef.current = false;
      }
    },
    [fetchPage, updateFeed],
  );

  const appendPending = useCallback(
    (peer: string, item: ClientDecryptedMessageItem) =>
      updateFeed(peer, (current) => ({
        ...current,
        messages: [...current.messages, item],
      })),
    [updateFeed],
  );

  const removeMessage = useCallback(
    (peer: string, id: string) =>
      updateFeed(peer, (current) => ({
        ...current,
        messages: current.messages.filter((m) => m.message_id !== id),
      })),
    [updateFeed],
  );

  const replaceText = useCallback(
    (peer: string, id: string, text: string) =>
      updateFeed(peer, (current) => ({
        ...current,
        messages: current.messages.map((m) =>
          m.message_id === id ? { ...m, decrypted_text: text, is_edited: true } : m,
        ),
      })),
    [updateFeed],
  );

  /** Сервер принял сообщение: временная копия исчезнет вместе с приходом настоящей. */
  const confirmPending = useCallback(
    async (peer: string, pendingId: string, sentId: string) => {
      sentIdsRef.current.set(pendingId, sentId);
      await loadLatest(peer);
    },
    [loadLatest],
  );

  /** То же сообщение, каким оно стало: принятым сервером, изменённым или прочитанным. */
  const latest = (message: ClientDecryptedMessageItem): ClientDecryptedMessageItem => {
    const id = sentIdsRef.current.get(message.message_id) ?? message.message_id;
    const shown = messages.find((m) => m.message_id === id);
    return shown ?? (id === message.message_id ? message : { ...message, message_id: id });
  };

  return {
    messages,
    latest,
    hasOlder: isCurrent && Boolean(feed.olderCursor),
    loadLatest,
    loadOlder,
    appendPending,
    removeMessage,
    replaceText,
    confirmPending,
  };
}

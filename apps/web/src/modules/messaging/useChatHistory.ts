import { useCallback, useRef, useState } from "react";
import { fetchHistory, type HistoryPage, type HistoryQuery } from "../../lib/chatApi";
import { errorText } from "../../lib/errors";
import type { ClientDecryptedMessageItem } from "../../lib/protoWire";
import { isPendingId, mergeFreshPages, prependOlder } from "../shared/messageList";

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

interface LoadOptions {
  wholeFeed?: boolean;
  isRepeat?: boolean;
}

export function useChatHistory(
  activeUsername: string,
  selectedPeer: string,
  onError: (message: string) => void,
  onMissed: (err: unknown) => void,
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

  const reportFailure = useCallback(
    (err: unknown) => onError(errorText(err, "Не удалось загрузить сообщения")),
    [onError],
  );

  /** Страница истории или `null`, если она не загрузилась. */
  const fetchPage = useCallback(
    async (
      peer: string,
      query: HistoryQuery,
      onFailed: (err: unknown) => void = reportFailure,
    ): Promise<HistoryPage | null> => {
      try {
        return await fetchHistory(peer, query);
      } catch (err) {
        if (peer === peerRef.current) onFailed(err);
        return null;
      }
    },
    [reportFailure],
  );

  /**
   * Перечитывает конец истории. С `wholeFeed` перечитывается вся показанная часть:
   * так видны правки и удаления старых сообщений. С `isRepeat` о неудаче не сообщается:
   * человек о ней уже знает.
   */
  const loadLatest = useCallback(
    async (
      peer: string,
      { wholeFeed = false, isRepeat = false }: LoadOptions = {},
    ): Promise<ClientDecryptedMessageItem | null> => {
      if (!peer) return null;
      requestSeqRef.current += 1;
      const seq = requestSeqRef.current;
      const shown = feedRef.current.peer === peer ? feedRef.current.messages : EMPTY;
      const oldestShown = shown.find((m) => !isPendingId(m.message_id));

      const noteFailure = (err: unknown) => {
        onMissed(err);
        if (!isRepeat) reportFailure(err);
      };

      let collected = EMPTY;
      let cursor = "";
      for (let page = 0; page < MAX_PAGES; page += 1) {
        const limit = wholeFeed ? MAX_PAGE_SIZE : PAGE_SIZE;
        const loaded = await fetchPage(peer, { before: cursor, limit }, noteFailure);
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
    [activeUsername, fetchPage, onMissed, reportFailure, updateFeed],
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
          const limit = untilId ? MAX_PAGE_SIZE : PAGE_SIZE;
          const loaded = await fetchPage(peer, { before: cursor, limit });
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

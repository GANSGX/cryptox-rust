import { useCallback, useRef, useState } from "react";
import {
  callClientWireProtobuf,
  ClientWireOp,
  type ClientDecryptedMessageItem,
} from "../../lib/protoWire";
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
  const confirmedIdsRef = useRef(new Set<string>());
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

  const fetchPage = useCallback(
    (peer: string, before: string, limit: number) =>
      callClientWireProtobuf({
        op: ClientWireOp.FetchChatHistory,
        caller_username: activeUsername,
        peer_username: peer,
        before_message_id_short: before,
        limit,
      }),
    [activeUsername],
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
      const oldestShown = shown.find((m) => !isPendingId(m.message_id_short));

      let collected = EMPTY;
      let cursor = "";
      for (let page = 0; page < MAX_PAGES; page += 1) {
        const resp = await fetchPage(peer, cursor, wholeFeed ? MAX_PAGE_SIZE : PAGE_SIZE);
        if (!resp.ok) {
          if (peer === peerRef.current) onError(resp.error_message);
          return null;
        }
        collected = [...resp.messages, ...collected];
        cursor = resp.next_before_message_id_short;
        const isCovered = !oldestShown || cursor <= oldestShown.message_id_short;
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
          confirmedIdsRef.current,
        );
        return {
          peer,
          messages: merged.messages,
          olderCursor: merged.keptOlder ? current.olderCursor : cursor,
        };
      });
      return collected.at(-1) ?? null;
    },
    [activeUsername, fetchPage, onError, updateFeed],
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
          const resp = await fetchPage(peer, cursor, untilId ? MAX_PAGE_SIZE : PAGE_SIZE);
          if (!resp.ok) {
            onError(resp.error_message);
            break;
          }
          collected = [...resp.messages, ...collected];
          cursor = resp.next_before_message_id_short;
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
    [fetchPage, onError, updateFeed],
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
        messages: current.messages.filter((m) => m.message_id_short !== id),
      })),
    [updateFeed],
  );

  const replaceText = useCallback(
    (peer: string, id: string, text: string) =>
      updateFeed(peer, (current) => ({
        ...current,
        messages: current.messages.map((m) =>
          m.message_id_short === id ? { ...m, decrypted_text: text, is_edited: true } : m,
        ),
      })),
    [updateFeed],
  );

  /** Сервер принял сообщение: временная копия исчезнет вместе с приходом настоящей. */
  const confirmPending = useCallback(
    async (peer: string, pendingId: string) => {
      confirmedIdsRef.current.add(pendingId);
      await loadLatest(peer);
    },
    [loadLatest],
  );

  return {
    messages,
    hasOlder: isCurrent && Boolean(feed.olderCursor),
    loadLatest,
    loadOlder,
    appendPending,
    removeMessage,
    replaceText,
    confirmPending,
  };
}

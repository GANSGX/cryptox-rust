import { useCallback, useEffect, useMemo, useRef, useState, useSyncExternalStore } from "react";
import { fetchChats, pinnedChats, searchPeople } from "../../lib/chatApi";
import type { ClientDecryptedMessageItem, ClientDirectoryPeer } from "../../lib/protoWire";
import { formatMessageSummaryLabel, type PeerChatSummary } from "../shared/chatFormatters";
import { isPendingId } from "../shared/messageList";
import {
  emptySavedChat,
  lastActivityMs,
  matchesChat,
  orderChats,
  withSavedTitle,
  type PeersByName,
} from "./chatOrder";

const SEARCH_DELAY_MS = 180;
/** Серия событий подряд обновляет список одним запросом. */
const REFRESH_DELAY_MS = 250;

/** Результаты поиска не содержат сведений о переписке, поэтому известные сохраняются. */
function mergeFound(known: PeersByName, found: ClientDirectoryPeer[]): PeersByName {
  const next = { ...known };
  for (const peer of found) {
    const { last_message, unread_count = 0 } = known[peer.username] ?? {};
    next[peer.username] = { ...peer, last_message, unread_count };
  }
  return next;
}

/** В списке чатов решает сервер. Исключение: сообщение, которое еще отправляется. */
function mergeChats(known: PeersByName, chats: ClientDirectoryPeer[]): PeersByName {
  const next = { ...known };
  for (const peer of chats) {
    const shown = known[peer.username]?.last_message;
    const isStillSending =
      shown !== undefined &&
      isPendingId(shown.message_id) &&
      shown.timestamp_ms > lastActivityMs(peer);
    next[peer.username] = isStillSending ? { ...peer, last_message: shown } : peer;
  }
  return next;
}

export function useChatList(
  activeUsername: string,
  selectedPeer: string,
  searchQuery: string,
  onMissed: (err: unknown) => void,
) {
  const [peers, setPeers] = useState<PeersByName>(() => ({
    [activeUsername]: emptySavedChat(activeUsername),
  }));
  const [chatNames, setChatNames] = useState<string[]>([activeUsername]);
  const [pins] = useState(pinnedChats);
  const pinnedNames = useSyncExternalStore(pins.subscribe, pins.list);
  const [foundNames, setFoundNames] = useState<string[]>([]);
  const [isLoaded, setIsLoaded] = useState(false);
  const refreshTimerRef = useRef<number | undefined>(undefined);
  const query = searchQuery.trim().replace(/^@/, "");

  const refreshSeqRef = useRef(0);

  const refreshChats = useCallback(async () => {
    refreshSeqRef.current += 1;
    const seq = refreshSeqRef.current;
    try {
      const chats = (await fetchChats()).map((chat) => withSavedTitle(chat, activeUsername));
      // Медленный старый ответ не должен затереть более новый
      if (seq !== refreshSeqRef.current) return;
      setPeers((prev) => mergeChats(prev, chats));
      setChatNames((prev) => {
        const listed = chats.map((p) => p.username);
        return [...listed, ...prev.filter((name) => !listed.includes(name))];
      });
    } catch (err) {
      onMissed(err);
    } finally {
      setIsLoaded(true);
    }
  }, [activeUsername, onMissed]);

  const scheduleRefresh = useCallback(() => {
    window.clearTimeout(refreshTimerRef.current);
    refreshTimerRef.current = window.setTimeout(() => void refreshChats(), REFRESH_DELAY_MS);
  }, [refreshChats]);

  useEffect(() => {
    void refreshChats();
    return () => window.clearTimeout(refreshTimerRef.current);
  }, [refreshChats]);

  useEffect(() => {
    if (!query) {
      setFoundNames([]);
      return undefined;
    }
    let isStale = false;
    const timer = window.setTimeout(async () => {
      const found = await searchPeople(query).catch(() => null);
      if (isStale || !found) return;
      setPeers((prev) => mergeFound(prev, found));
      setFoundNames(found.map((p) => p.username));
    }, SEARCH_DELAY_MS);
    return () => {
      isStale = true;
      window.clearTimeout(timer);
    };
  }, [query]);

  const updatePeer = useCallback((name: string, change: Partial<ClientDirectoryPeer>) => {
    setPeers((prev) => (prev[name] ? { ...prev, [name]: { ...prev[name], ...change } } : prev));
  }, []);

  /** Показывает отправляемое сообщение в списке чатов, не дожидаясь сервера. */
  const noteSending = useCallback(
    (name: string, message: ClientDecryptedMessageItem) => {
      updatePeer(name, { last_message: message });
      setChatNames((prev) => (prev.includes(name) ? prev : [name, ...prev]));
    },
    [updatePeer],
  );

  /** Отправка не удалась: возвращаем в список настоящее последнее сообщение. */
  const forgetSending = useCallback(
    (name: string) => {
      updatePeer(name, { last_message: undefined });
      scheduleRefresh();
    },
    [scheduleRefresh, updatePeer],
  );

  const markReadLocally = useCallback(
    (name: string) => updatePeer(name, { unread_count: 0 }),
    [updatePeer],
  );

  /** Чаты с перепиской и «Избранное», как они идут в списке. */
  const allChats = useMemo(
    () => orderChats(chatNames.map((name) => peers[name]).filter(Boolean), pinnedNames),
    [chatNames, peers, pinnedNames],
  );

  const visibleChats = useMemo(() => {
    if (query) {
      const saved = [peers[activeUsername]].filter((chat) => matchesChat(chat, query));
      return [...saved, ...foundNames.map((name) => peers[name]).filter(Boolean)];
    }
    if (!isLoaded) return [];
    // Новый собеседник, которому еще ничего не написали
    const isNew = selectedPeer !== "" && !chatNames.includes(selectedPeer) && peers[selectedPeer];
    return isNew ? orderChats([...allChats, peers[selectedPeer]], pinnedNames) : allChats;
  }, [activeUsername, allChats, chatNames, foundNames, isLoaded, peers, pinnedNames, query, selectedPeer]);

  const chatSummaries = useMemo(() => {
    const summaries: Record<string, PeerChatSummary> = {};
    for (const { username, last_message: last } of Object.values(peers)) {
      if (!last) continue;
      summaries[username] = {
        lastText: formatMessageSummaryLabel(last),
        timestampMs: last.timestamp_ms,
        isMine: last.sender_username === activeUsername,
        isReadByPeer: last.is_read_by_peer,
      };
    }
    return summaries;
  }, [activeUsername, peers]);

  return {
    peers,
    allChats,
    chatNames,
    pinnedNames,
    togglePin: (name: string) => pins.toggle(name),
    visibleChats,
    chatSummaries,
    isLoaded,
    refreshChats,
    scheduleRefresh,
    updatePeer,
    noteSending,
    forgetSending,
    markReadLocally,
  };
}

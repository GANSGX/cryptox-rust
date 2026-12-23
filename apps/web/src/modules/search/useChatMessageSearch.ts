import React, { useCallback, useEffect, useRef, useState } from "react";
import { matchesSearch, searchChat, type DateRange } from "../../lib/chatSearch";
import type { ClientDecryptedMessageItem } from "../../lib/protoWire";
import { useSearchCalendar, type CalendarSelection } from "./useSearchCalendar";

const RESULTS_PAGE = 20;

export interface UseChatMessageSearchParams {
  selectedPeer: string;
  messages: ClientDecryptedMessageItem[];
  /** Догружает историю до сообщения, если его еще нет в ленте. */
  onLoadUntil: (messageId: string) => Promise<void>;
  revealMessage: (messageId: string) => boolean;
}

export function useChatMessageSearch({
  selectedPeer,
  messages,
  onLoadUntil,
  revealMessage,
}: UseChatMessageSearchParams) {
  const [chatSearchOpen, setChatSearchOpen] = useState<boolean>(false);
  const [searchDropdownOpen, setSearchDropdownOpen] = useState<boolean>(true);
  const [chatSearchQuery, setChatSearchQuery] = useState<string>("");
  const [chatSearchResults, setChatSearchResults] = useState<
    ClientDecryptedMessageItem[]
  >([]);
  const [chatSearchNextCursor, setChatSearchNextCursor] = useState<string>("");
  const [chatSearchLoading, setChatSearchLoading] = useState<boolean>(false);
  const [chatSearchLoadingMore, setChatSearchLoadingMore] =
    useState<boolean>(false);
  const [activeSearchMatchIdx, setActiveSearchMatchIdx] = useState<number>(-1);

  const calendar = useSearchCalendar((selection) => void applyDates(selection));
  const { appliedDateRange, setAppliedDateRange, closeAndClearDates } = calendar;

  const chatSearchInputRef = useRef<HTMLInputElement | null>(null);
  const searchSeqRef = useRef<number>(0);
  const selectedPeerRef = useRef<string>(selectedPeer);
  const messagesRef = useRef<ClientDecryptedMessageItem[]>(messages);

  selectedPeerRef.current = selectedPeer;
  messagesRef.current = messages;

  /** Убирает результаты и останавливает поиск, который еще идет. */
  const dropResults = useCallback(() => {
    searchSeqRef.current += 1;
    setChatSearchLoading(false);
    setChatSearchLoadingMore(false);
    setChatSearchResults([]);
    setChatSearchNextCursor("");
    setActiveSearchMatchIdx(-1);
  }, []);

  const resetSearchForNewPeer = useCallback(() => {
    setChatSearchOpen(false);
    setSearchDropdownOpen(true);
    setChatSearchQuery("");
    dropResults();
    closeAndClearDates();
  }, [closeAndClearDates, dropResults]);

  useEffect(() => {
    resetSearchForNewPeer();
  }, [selectedPeer, resetSearchForNewPeer]);

  /** Ищет с конца переписки или, если задан `before`, продолжает прошлый поиск. */
  const runChatMessageSearch = useCallback(
    async (text: string, range: DateRange | null, before: string) => {
      const peer = selectedPeerRef.current;
      if (!peer) return;
      searchSeqRef.current += 1;
      const seq = searchSeqRef.current;
      const isStale = () => seq !== searchSeqRef.current;

      if (before) {
        setChatSearchLoadingMore(true);
      } else {
        setChatSearchLoading(true);
        // Совпадения из открытой части чата видны сразу, не дожидаясь остальной истории
        const instant = messagesRef.current.filter((m) => matchesSearch(m, text, range));
        setChatSearchResults(instant.reverse().slice(0, RESULTS_PAGE));
        setActiveSearchMatchIdx(instant.length > 0 ? 0 : -1);
      }

      try {
        const page = await searchChat({ peer, text, range, before, limit: RESULTS_PAGE, isStale });
        if (isStale()) return;
        setChatSearchResults((prev) => (before ? [...prev, ...page.messages] : page.messages));
        setChatSearchNextCursor(page.nextBefore);
        if (!before) setActiveSearchMatchIdx(page.messages.length > 0 ? 0 : -1);
      } catch {
        // Остаются совпадения из открытой части чата
      } finally {
        if (!isStale()) {
          setChatSearchLoading(false);
          setChatSearchLoadingMore(false);
        }
      }
    },
    [],
  );

  useEffect(() => {
    if (!chatSearchOpen) return;
    if (!chatSearchQuery.trim() && !appliedDateRange) {
      dropResults();
      return;
    }
    const timer = window.setTimeout(() => {
      void runChatMessageSearch(chatSearchQuery, appliedDateRange, "");
    }, 100);
    return () => window.clearTimeout(timer);
  }, [chatSearchOpen, chatSearchQuery, appliedDateRange, dropResults, runChatMessageSearch]);

  const handleSearchDropdownScroll = (e: React.UIEvent<HTMLDivElement>) => {
    const el = e.currentTarget;
    if (
      el.scrollTop + el.clientHeight >= el.scrollHeight - 60 &&
      !chatSearchLoadingMore &&
      chatSearchNextCursor
    ) {
      void runChatMessageSearch(chatSearchQuery, appliedDateRange, chatSearchNextCursor);
    }
  };

  const jumpToMessage = useCallback(
    async (messageId: string) => {
      if (!messageId || revealMessage(messageId)) return;
      const peer = selectedPeerRef.current;
      await onLoadUntil(messageId);
      if (selectedPeerRef.current !== peer) return;
      // Элемент появится после отрисовки догруженных страниц
      window.requestAnimationFrame(() =>
        window.requestAnimationFrame(() => revealMessage(messageId)),
      );
    },
    [onLoadUntil, revealMessage],
  );

  const jumpToSearchResult = useCallback(
    async (msg: ClientDecryptedMessageItem, idx?: number) => {
      if (typeof idx === "number") setActiveSearchMatchIdx(idx);
      setSearchDropdownOpen(false);
      await jumpToMessage(msg.message_id);
    },
    [jumpToMessage],
  );

  const stepSearchMatch = (direction: "older" | "newer") => {
    if (chatSearchResults.length === 0) return;
    let nextIdx = activeSearchMatchIdx;
    if (direction === "older") {
      nextIdx =
        activeSearchMatchIdx < chatSearchResults.length - 1
          ? activeSearchMatchIdx + 1
          : 0;
    } else {
      nextIdx =
        activeSearchMatchIdx > 0
          ? activeSearchMatchIdx - 1
          : chatSearchResults.length - 1;
    }
    const target = chatSearchResults[nextIdx];
    if (target) {
      void jumpToSearchResult(target, nextIdx);
    }
  };

  const handleOpenChatSearch = () => {
    setChatSearchOpen(true);
    setSearchDropdownOpen(true);
    window.setTimeout(() => {
      chatSearchInputRef.current?.focus();
    }, 35);
  };

  const handleCloseChatSearch = () => {
    resetSearchForNewPeer();
  };

  const clearSearch = () => {
    setChatSearchQuery("");
    setAppliedDateRange(null);
    dropResults();
    setSearchDropdownOpen(true);
    chatSearchInputRef.current?.focus();
  };

  /** Выбранный день открывается сразу на его последнем сообщении, период только фильтрует. */
  const applyDates = async ({ range, isSingleDay }: CalendarSelection) => {
    setChatSearchOpen(true);
    const jumpsToDay = isSingleDay && !chatSearchQuery.trim();
    setSearchDropdownOpen(!jumpsToDay);
    if (!jumpsToDay) return;
    const peer = selectedPeerRef.current;
    const isStale = () => selectedPeerRef.current !== peer;
    const day = { peer, text: "", range, before: "", limit: RESULTS_PAGE, isStale };
    const page = await searchChat(day).catch(() => null);
    if (!page || isStale()) return;
    setChatSearchResults(page.messages);
    setChatSearchNextCursor(page.nextBefore);
    if (page.messages.length > 0) {
      await jumpToSearchResult(page.messages[0], 0);
    } else {
      setSearchDropdownOpen(true);
    }
  };

  return {
    calendar,
    chatSearchOpen,
    searchDropdownOpen,
    setSearchDropdownOpen,
    chatSearchQuery,
    setChatSearchQuery,
    chatSearchResults,
    chatSearchLoading,
    chatSearchLoadingMore,
    activeSearchMatchIdx,
    chatSearchInputRef,
    handleSearchDropdownScroll,
    jumpToMessage,
    jumpToSearchResult,
    stepSearchMatch,
    clearSearch,
    handleOpenChatSearch,
    handleCloseChatSearch,
  };
}

import React, { useCallback, useEffect, useRef, useState } from "react";
import {
  callClientWireProtobuf,
  ClientWireOp,
  type ClientDecryptedMessageItem,
} from "../../lib/protoWire";
import { useSearchCalendar, type CalendarSelection } from "./useSearchCalendar";

const RESULTS_PAGE = 20;

export interface UseChatMessageSearchParams {
  activeUsername: string;
  selectedPeer: string;
  messages: ClientDecryptedMessageItem[];
  /** Догружает историю до сообщения, если его еще нет в ленте. */
  onLoadUntil: (messageId: string) => Promise<void>;
  revealMessage: (messageId: string) => boolean;
}

export function useChatMessageSearch({
  activeUsername,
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
  const [chatSearchHasMore, setChatSearchHasMore] = useState<boolean>(false);
  const [chatSearchNextCursor, setChatSearchNextCursor] = useState<string>("");
  const [chatSearchLoading, setChatSearchLoading] = useState<boolean>(false);
  const [chatSearchLoadingMore, setChatSearchLoadingMore] =
    useState<boolean>(false);
  const [activeSearchMatchIdx, setActiveSearchMatchIdx] = useState<number>(-1);

  const calendar = useSearchCalendar((selection) => void applyDates(selection));
  const { appliedDateRange, setAppliedDateRange, closeAndClearDates } = calendar;

  const chatSearchInputRef = useRef<HTMLInputElement | null>(null);
  const searchSeqRef = useRef<number>(0);
  const activeUserRef = useRef<string>(activeUsername);
  const selectedPeerRef = useRef<string>(selectedPeer);
  const messagesRef = useRef<ClientDecryptedMessageItem[]>(messages);

  activeUserRef.current = activeUsername;
  selectedPeerRef.current = selectedPeer;
  messagesRef.current = messages;

  const resetSearchForNewPeer = useCallback(() => {
    setChatSearchOpen(false);
    setSearchDropdownOpen(true);
    setChatSearchQuery("");
    setChatSearchResults([]);
    setChatSearchHasMore(false);
    setChatSearchNextCursor("");
    setActiveSearchMatchIdx(-1);
    closeAndClearDates();
  }, [closeAndClearDates]);

  useEffect(() => {
    resetSearchForNewPeer();
  }, [selectedPeer, resetSearchForNewPeer]);

  const runChatMessageSearch = useCallback(
    async (
      query: string,
      dateRange: { fromMs: number; toMs: number } | null,
      cursorShort: string,
      append: boolean
    ) => {
      const peer = selectedPeerRef.current;
      const caller = activeUserRef.current;
      if (!peer || !caller) return;
      if (!query.trim() && !dateRange) {
        setChatSearchResults([]);
        setChatSearchHasMore(false);
        setChatSearchNextCursor("");
        setActiveSearchMatchIdx(-1);
        return;
      }

      const seq = ++searchSeqRef.current;
      if (append) {
        setChatSearchLoadingMore(true);
      } else {
        setChatSearchLoading(true);
        const qLower = query.trim().toLowerCase();
        const instantMatches = messagesRef.current
          .filter((m) => {
            if (qLower && !m.decrypted_text.toLowerCase().includes(qLower)) {
              return false;
            }
            if (
              dateRange &&
              (m.timestamp_ms < dateRange.fromMs ||
                m.timestamp_ms > dateRange.toMs)
            ) {
              return false;
            }
            return true;
          })
          .slice()
          .reverse()
          .slice(0, RESULTS_PAGE);
        if (instantMatches.length > 0) {
          setChatSearchResults(instantMatches);
          setActiveSearchMatchIdx(0);
        }
      }

      try {
        const resp = await callClientWireProtobuf({
          op: ClientWireOp.SearchChatMessages,
          caller_username: caller,
          peer_username: peer,
          search_query: query.trim(),
          date_from_ms: dateRange?.fromMs ?? 0,
          date_to_ms: dateRange?.toMs ?? 0,
          before_message_id_short: cursorShort,
          limit: RESULTS_PAGE,
        });
        if (seq !== searchSeqRef.current) return;
        if (resp.ok) {
          setChatSearchResults((prev) =>
            append ? [...prev, ...resp.messages] : resp.messages
          );
          setChatSearchHasMore(resp.has_more);
          setChatSearchNextCursor(resp.next_before_message_id_short);
          if (!append) {
            setActiveSearchMatchIdx(resp.messages.length > 0 ? 0 : -1);
          }
        }
      } finally {
        if (seq === searchSeqRef.current) {
          setChatSearchLoading(false);
          setChatSearchLoadingMore(false);
        }
      }
    },
    []
  );

  useEffect(() => {
    if (!chatSearchOpen) return;
    if (!chatSearchQuery.trim() && !appliedDateRange) {
      setChatSearchResults([]);
      setChatSearchHasMore(false);
      setChatSearchNextCursor("");
      setActiveSearchMatchIdx(-1);
      return;
    }
    const timer = window.setTimeout(() => {
      void runChatMessageSearch(chatSearchQuery, appliedDateRange, "", false);
    }, 100);
    return () => window.clearTimeout(timer);
  }, [chatSearchOpen, chatSearchQuery, appliedDateRange, runChatMessageSearch]);

  const handleSearchDropdownScroll = (e: React.UIEvent<HTMLDivElement>) => {
    const el = e.currentTarget;
    if (
      el.scrollTop + el.clientHeight >= el.scrollHeight - 60 &&
      chatSearchHasMore &&
      !chatSearchLoadingMore &&
      chatSearchNextCursor
    ) {
      void runChatMessageSearch(
        chatSearchQuery,
        appliedDateRange,
        chatSearchNextCursor,
        true
      );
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
      await jumpToMessage(msg.message_id_short);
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
    setChatSearchResults([]);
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
    const resp = await callClientWireProtobuf({
      op: ClientWireOp.SearchChatMessages,
      caller_username: activeUserRef.current,
      peer_username: peer,
      date_from_ms: range.fromMs,
      date_to_ms: range.toMs,
      limit: RESULTS_PAGE,
    });
    if (!resp.ok || selectedPeerRef.current !== peer) return;
    setChatSearchResults(resp.messages);
    setChatSearchHasMore(resp.has_more);
    setChatSearchNextCursor(resp.next_before_message_id_short);
    if (resp.messages.length > 0) {
      await jumpToSearchResult(resp.messages[0], 0);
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

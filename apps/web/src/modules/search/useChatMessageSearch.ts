import React, { useCallback, useEffect, useRef, useState } from "react";
import {
  callClientWireProtobuf,
  ClientWireOp,
  type ClientDecryptedMessageItem,
} from "../../lib/protoWire";
import {
  isSameCalendarDay,
  mergeMessagesChronologically,
  type AppliedDateRange,
} from "../messaging/chatFormatters";

export interface UseChatMessageSearchParams {
  activeUsername: string;
  selectedPeer: string;
  messages: ClientDecryptedMessageItem[];
  setMessages: React.Dispatch<
    React.SetStateAction<ClientDecryptedMessageItem[]>
  >;
  suppressAutoScrollRef: React.RefObject<boolean>;
  findMessageBubbleElement: (
    shortId: string,
    ratchetStep?: number
  ) => HTMLElement | null;
  scrollContainerToElement: (
    el: HTMLElement,
    behavior?: ScrollBehavior
  ) => void;
  pulseMessageHighlight: (highlightKey: string) => void;
}

export function useChatMessageSearch({
  activeUsername,
  selectedPeer,
  messages,
  setMessages,
  suppressAutoScrollRef,
  findMessageBubbleElement,
  scrollContainerToElement,
  pulseMessageHighlight,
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

  const [calendarOpen, setCalendarOpen] = useState<boolean>(false);
  const [calendarSlideDir, setCalendarSlideDir] = useState<1 | -1>(1);
  const [calendarViewDate, setCalendarViewDate] = useState<Date>(
    () => new Date()
  );
  const [calendarMode, setCalendarMode] = useState<"day" | "period">("day");
  const [calStartDate, setCalStartDate] = useState<Date | null>(
    () => new Date()
  );
  const [calEndDate, setCalEndDate] = useState<Date | null>(null);
  const [appliedDateRange, setAppliedDateRange] =
    useState<AppliedDateRange | null>(null);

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
    setAppliedDateRange(null);
    setCalendarOpen(false);
  }, []);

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
          .slice(0, 20);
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
          limit: 20,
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

  const jumpToSearchResult = useCallback(
    async (
      msg: ClientDecryptedMessageItem,
      idx?: number,
      collapseDropdown = true
    ) => {
      if (typeof idx === "number") {
        setActiveSearchMatchIdx(idx);
      }
      if (collapseDropdown) {
        setSearchDropdownOpen(false);
      }

      const highlightKey = `${msg.message_id_short}-${msg.ratchet_step}`;
      const existingEl = findMessageBubbleElement(
        msg.message_id_short,
        msg.ratchet_step
      );
      if (existingEl) {
        scrollContainerToElement(existingEl, "smooth");
        pulseMessageHighlight(highlightKey);
        return;
      }

      const peer = selectedPeerRef.current;
      const caller = activeUserRef.current;
      if (!peer || !caller) return;
      const hist = await callClientWireProtobuf({
        op: ClientWireOp.FetchChatHistory,
        caller_username: caller,
        peer_username: peer,
        date_to_ms: msg.timestamp_ms + 60_000,
        limit: 80,
      });
      if (hist.ok && hist.messages.length > 0) {
        suppressAutoScrollRef.current = true;
        setMessages((prev) => mergeMessagesChronologically(prev, hist.messages));
        window.requestAnimationFrame(() => {
          window.requestAnimationFrame(() => {
            const el = findMessageBubbleElement(
              msg.message_id_short,
              msg.ratchet_step
            );
            if (el) {
              scrollContainerToElement(el, "smooth");
              pulseMessageHighlight(highlightKey);
            }
          });
        });
      }
    },
    [
      findMessageBubbleElement,
      pulseMessageHighlight,
      scrollContainerToElement,
      setMessages,
      suppressAutoScrollRef,
    ]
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
      void jumpToSearchResult(target, nextIdx, true);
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

  const handleCalendarDayClick = (day: Date) => {
    if (calendarMode === "day") {
      setCalStartDate(day);
      setCalEndDate(null);
      return;
    }
    if (!calStartDate || (calStartDate && calEndDate)) {
      setCalStartDate(day);
      setCalEndDate(null);
    } else if (day.getTime() < calStartDate.getTime()) {
      setCalEndDate(calStartDate);
      setCalStartDate(day);
    } else {
      setCalEndDate(day);
    }
  };

  const handleApplyCalendar = async () => {
    if (!calStartDate) return;
    const start = new Date(
      calStartDate.getFullYear(),
      calStartDate.getMonth(),
      calStartDate.getDate(),
      0,
      0,
      0,
      0
    ).getTime();
    const endDateObj = calEndDate ?? calStartDate;
    const end = new Date(
      endDateObj.getFullYear(),
      endDateObj.getMonth(),
      endDateObj.getDate(),
      23,
      59,
      59,
      999
    ).getTime();

    const fmt = (d: Date) =>
      d.toLocaleDateString("ru-RU", { day: "numeric", month: "short" });
    const label =
      calEndDate && !isSameCalendarDay(start, end)
        ? `${fmt(calStartDate)} – ${fmt(endDateObj)}`
        : fmt(calStartDate);

    setCalendarOpen(false);
    setChatSearchOpen(true);
    setAppliedDateRange({ fromMs: start, toMs: end, label });

    if (calendarMode === "day" && !chatSearchQuery.trim()) {
      setSearchDropdownOpen(false);
      const peer = selectedPeerRef.current;
      const caller = activeUserRef.current;
      if (peer && caller) {
        const resp = await callClientWireProtobuf({
          op: ClientWireOp.SearchChatMessages,
          caller_username: caller,
          peer_username: peer,
          date_from_ms: start,
          date_to_ms: end,
          limit: 20,
        });
        if (resp.ok) {
          setChatSearchResults(resp.messages);
          setChatSearchHasMore(resp.has_more);
          setChatSearchNextCursor(resp.next_before_message_id_short);
          if (resp.messages.length > 0) {
            void jumpToSearchResult(resp.messages[0], 0, true);
          } else {
            setSearchDropdownOpen(true);
          }
        }
      }
    } else {
      setSearchDropdownOpen(true);
    }
  };

  return {
    chatSearchOpen,
    searchDropdownOpen,
    setSearchDropdownOpen,
    chatSearchQuery,
    setChatSearchQuery,
    chatSearchResults,
    setChatSearchResults,
    chatSearchLoading,
    chatSearchLoadingMore,
    activeSearchMatchIdx,
    calendarOpen,
    setCalendarOpen,
    calendarSlideDir,
    setCalendarSlideDir,
    calendarViewDate,
    setCalendarViewDate,
    calendarMode,
    setCalendarMode,
    calStartDate,
    calEndDate,
    setCalEndDate,
    appliedDateRange,
    setAppliedDateRange,
    chatSearchInputRef,
    handleSearchDropdownScroll,
    jumpToSearchResult,
    stepSearchMatch,
    handleOpenChatSearch,
    handleCloseChatSearch,
    handleCalendarDayClick,
    handleApplyCalendar,
  };
}

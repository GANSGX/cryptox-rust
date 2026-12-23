import { useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import type { ClientDecryptedMessageItem } from "../../lib/protoWire";

export interface UseChatScrollControllerParams {
  activeUsername: string;
  selectedPeer: string;
  messages: ClientDecryptedMessageItem[];
  hasComposeBanner: boolean;
  hasOlder: boolean;
  onLoadOlder: () => void;
}

/** Старые сообщения начинают грузиться заранее, до упора в верхний край. */
const LOAD_OLDER_THRESHOLD_PX = 600;

export function useChatScrollController({
  activeUsername,
  selectedPeer,
  messages,
  hasComposeBanner,
  hasOlder,
  onLoadOlder,
}: UseChatScrollControllerParams) {
  const [highlightedMessageId, setHighlightedMessageId] = useState<string>("");
  const [showScrollToBottom, setShowScrollToBottom] = useState<boolean>(false);
  const [unseenBelowCount, setUnseenBelowCount] = useState<number>(0);

  const messagesContainerRef = useRef<HTMLDivElement | null>(null);
  const messagesEndRef = useRef<HTMLDivElement | null>(null);
  const isNearBottomRef = useRef<boolean>(true);
  const prevMessagesLenRef = useRef<number>(0);
  const prevLastMsgKeyRef = useRef<string>("");
  const feedEdgeRef = useRef({ firstId: "", lastId: "", height: 0 });
  const highlightTimerRef = useRef<number | undefined>(undefined);

  const scrollToBottom = useCallback((behavior: ScrollBehavior = "smooth") => {
    window.requestAnimationFrame(() => {
      const el = messagesContainerRef.current;
      if (el) {
        el.scrollTo({ top: el.scrollHeight, behavior });
      }
    });
    isNearBottomRef.current = true;
    setShowScrollToBottom(false);
    setUnseenBelowCount(0);
  }, []);

  const scrollContainerToElement = useCallback(
    (el: HTMLElement, behavior: ScrollBehavior = "smooth") => {
      const container = messagesContainerRef.current;
      if (!container) return;
      const cRect = container.getBoundingClientRect();
      const eRect = el.getBoundingClientRect();
      const rawTargetTop =
        container.scrollTop +
        (eRect.top - cRect.top) -
        cRect.height / 2 +
        eRect.height / 2;
      const maxScroll = Math.max(
        0,
        container.scrollHeight - container.clientHeight,
      );
      container.scrollTo({
        top: Math.max(0, Math.min(rawTargetTop, maxScroll)),
        behavior,
      });
    },
    [],
  );

  const findMessageBubbleElement = useCallback(
    (shortId: string): HTMLElement | null => {
      if (!shortId) return null;
      const container = messagesContainerRef.current;
      if (!container) return null;
      return container.querySelector<HTMLElement>(
        `[data-msg-short="${CSS.escape(shortId)}"]`,
      );
    },
    [],
  );

  const pulseMessageHighlight = useCallback((highlightKey: string) => {
    if (highlightTimerRef.current) {
      window.clearTimeout(highlightTimerRef.current);
    }
    setHighlightedMessageId(highlightKey);
    highlightTimerRef.current = window.setTimeout(() => {
      setHighlightedMessageId((curr) =>
        curr === highlightKey ? "" : curr,
      );
    }, 1850);
  }, []);

  /** Прокручивает к сообщению. `false`: в ленте его пока нет. */
  const revealMessage = useCallback(
    (id: string): boolean => {
      const el = findMessageBubbleElement(id);
      if (!el) return false;
      scrollContainerToElement(el, "smooth");
      pulseMessageHighlight(id);
      return true;
    },
    [findMessageBubbleElement, scrollContainerToElement, pulseMessageHighlight],
  );

  const handleMessagesScroll = useCallback(() => {
    const el = messagesContainerRef.current;
    if (!el) return;
    const distanceFromBottom = el.scrollHeight - el.scrollTop - el.clientHeight;
    const nearBottom = distanceFromBottom <= 130;
    isNearBottomRef.current = nearBottom;
    setShowScrollToBottom(!nearBottom);
    if (nearBottom) {
      setUnseenBelowCount(0);
    }
    if (hasOlder && el.scrollTop < LOAD_OLDER_THRESHOLD_PX) onLoadOlder();
  }, [hasOlder, onLoadOlder]);

  // Сообщения, добавленные сверху, не должны сдвигать то, что человек сейчас читает
  useLayoutEffect(() => {
    const el = messagesContainerRef.current;
    if (!el) return;
    const firstId = messages[0]?.message_id_short ?? "";
    const lastId = messages.at(-1)?.message_id_short ?? "";
    const before = feedEdgeRef.current;
    if (before.firstId && firstId !== before.firstId && lastId === before.lastId) {
      el.scrollTop += el.scrollHeight - before.height;
    }
    feedEdgeRef.current = { firstId, lastId, height: el.scrollHeight };
    // Короткая страница не заполнила экран, прокрутить ее нельзя
    if (hasOlder && el.scrollHeight <= el.clientHeight) onLoadOlder();
  }, [messages, hasOlder, onLoadOlder]);

  const resetPeerScrollState = useCallback(() => {
    isNearBottomRef.current = true;
    prevMessagesLenRef.current = 0;
    prevLastMsgKeyRef.current = "";
    setShowScrollToBottom(false);
    setUnseenBelowCount(0);
  }, []);

  useEffect(() => {
    if (hasComposeBanner && isNearBottomRef.current) {
      scrollToBottom("smooth");
    }
  }, [hasComposeBanner, scrollToBottom]);

  useEffect(() => {
    const prevLen = prevMessagesLenRef.current;
    const currLen = messages.length;
    const lastMsg = currLen > 0 ? messages[currLen - 1] : undefined;
    const currLastKey = lastMsg
      ? lastMsg.message_id_short
      : "";
    const prevLastKey = prevLastMsgKeyRef.current;

    prevMessagesLenRef.current = currLen;
    prevLastMsgKeyRef.current = currLastKey;

    if (currLen === 0) return;

    const isNewTailMessage = currLen > prevLen && currLastKey !== prevLastKey;
    const sentByMeNow =
      isNewTailMessage && lastMsg?.sender_username === activeUsername;

    if (
      prevLen === 0 ||
      sentByMeNow ||
      (isNewTailMessage && isNearBottomRef.current)
    ) {
      scrollToBottom(prevLen === 0 ? "auto" : "smooth");
    } else if (isNewTailMessage) {
      setUnseenBelowCount((prev) => prev + (currLen - prevLen));
    }
  }, [messages, activeUsername, selectedPeer, scrollToBottom]);

  return {
    messagesContainerRef,
    messagesEndRef,
    highlightedMessageId,
    showScrollToBottom,
    unseenBelowCount,
    scrollToBottom,
    revealMessage,
    handleMessagesScroll,
    resetPeerScrollState,
  };
}

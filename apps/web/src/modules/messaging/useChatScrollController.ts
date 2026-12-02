import { useCallback, useEffect, useRef, useState } from "react";
import type { ClientDecryptedMessageItem } from "../../lib/protoWire";

export interface UseChatScrollControllerParams {
  activeUsername: string;
  selectedPeer: string;
  messages: ClientDecryptedMessageItem[];
  hasComposeBanner: boolean;
}

export function useChatScrollController({
  activeUsername,
  selectedPeer,
  messages,
  hasComposeBanner,
}: UseChatScrollControllerParams) {
  const [highlightedMessageId, setHighlightedMessageId] = useState<string>("");
  const [showScrollToBottom, setShowScrollToBottom] = useState<boolean>(false);
  const [unseenBelowCount, setUnseenBelowCount] = useState<number>(0);

  const messagesContainerRef = useRef<HTMLDivElement | null>(null);
  const messagesEndRef = useRef<HTMLDivElement | null>(null);
  const suppressAutoScrollRef = useRef<boolean>(false);
  const isNearBottomRef = useRef<boolean>(true);
  const prevMessagesLenRef = useRef<number>(0);
  const prevLastMsgKeyRef = useRef<string>("");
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
    (shortId: string, ratchetStep?: number): HTMLElement | null => {
      if (!shortId) return null;
      if (typeof ratchetStep === "number" && ratchetStep > 0) {
        const exact = document.getElementById(
          `msg-bubble-${shortId}-${ratchetStep}`,
        );
        if (exact) return exact;
      }
      const container = messagesContainerRef.current;
      if (!container) return null;
      const escaped =
        typeof CSS !== "undefined" && typeof CSS.escape === "function"
          ? CSS.escape(shortId)
          : shortId.replaceAll('"', "");
      return container.querySelector<HTMLElement>(
        `[data-msg-short="${escaped}"]`,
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

  const scrollToQuotedMessage = useCallback(
    (targetShortId: string) => {
      if (!targetShortId) return;
      const el = findMessageBubbleElement(targetShortId);
      if (el) {
        scrollContainerToElement(el, "smooth");
        pulseMessageHighlight(targetShortId);
      }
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
  }, []);

  const resetPeerScrollState = useCallback(() => {
    isNearBottomRef.current = true;
    suppressAutoScrollRef.current = false;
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
      ? `${lastMsg.message_id_short}-${lastMsg.ratchet_step}`
      : "";
    const prevLastKey = prevLastMsgKeyRef.current;

    prevMessagesLenRef.current = currLen;
    prevLastMsgKeyRef.current = currLastKey;

    if (currLen === 0) return;
    if (suppressAutoScrollRef.current) {
      suppressAutoScrollRef.current = false;
      return;
    }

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
    suppressAutoScrollRef,
    highlightedMessageId,
    showScrollToBottom,
    unseenBelowCount,
    scrollToBottom,
    scrollContainerToElement,
    findMessageBubbleElement,
    pulseMessageHighlight,
    scrollToQuotedMessage,
    handleMessagesScroll,
    resetPeerScrollState,
  };
}

import { useCallback, useEffect, useRef } from "react";
import { markChatRead } from "../../lib/chatApi";
import { forgetScanned } from "../../lib/chatSearch";
import type { ClientDecryptedMessageItem, ClientWireWsEvent } from "../../lib/protoWire";
import { useChatHistory } from "./useChatHistory";
import { useChatList } from "./useChatList";
import { usePeerActivity } from "./usePeerActivity";
import { useRealtimeSocket } from "./useRealtimeSocket";

const TYPING_SIGNAL_INTERVAL_MS = 1_200;

/** Связывает события сервера с открытым чатом и списком чатов. */
export function useRealtimeChatSync(
  activeUsername: string,
  selectedPeer: string,
  searchQuery: string,
  onError: (message: string) => void,
) {
  const chatList = useChatList(activeUsername, selectedPeer, searchQuery);
  const history = useChatHistory(activeUsername, selectedPeer, onError);
  const activity = usePeerActivity();
  const selectedPeerRef = useRef(selectedPeer);
  const lastTypingSentRef = useRef(0);
  selectedPeerRef.current = selectedPeer;

  const { markReadLocally, scheduleRefresh, updatePeer, noteSending, forgetSending } = chatList;
  const { loadLatest, appendPending, confirmPending, removeMessage } = history;

  /** Обновляет открытый чат. Прочитанным он становится, только если вкладка на виду. */
  const syncOpenChat = useCallback(
    async (peer: string, wholeFeed = false) => {
      const last = await loadLatest(peer, wholeFeed);
      const isIncoming = last !== null && last.sender_username !== activeUsername;
      if (!isIncoming || document.visibilityState !== "visible") return;
      markReadLocally(peer);
      // Не удалось отметить сейчас: отметка повторится при следующем обновлении чата
      await markChatRead(peer).catch(() => undefined);
      scheduleRefresh();
    },
    [activeUsername, loadLatest, markReadLocally, scheduleRefresh],
  );

  /** Часть событий потеряна: перечитывает список и открытый чат. */
  const catchUp = () => {
    forgetScanned(selectedPeerRef.current);
    scheduleRefresh();
    void syncOpenChat(selectedPeerRef.current, true);
  };

  const handleEvent = (event: ClientWireWsEvent) => {
    const other = event.sender === activeUsername ? event.recipient : event.sender;
    const isOpenChat = other === selectedPeerRef.current;
    switch (event.event_type) {
      case "presence_changed":
        updatePeer(event.sender, {
          is_online: event.recipient === "online",
          last_seen_ms: event.timestamp_ms || Date.now(),
        });
        break;
      case "new_message":
        forgetScanned(other);
        activity.clearActivity(event.sender);
        if (isOpenChat) void syncOpenChat(other);
        scheduleRefresh();
        break;
      case "message_changed":
        forgetScanned(other);
        if (isOpenChat) void syncOpenChat(other, true);
        scheduleRefresh();
        break;
      case "read_receipt":
        if (isOpenChat && event.sender !== activeUsername) void loadLatest(other);
        scheduleRefresh();
        break;
      case "typing":
      case "recording_voice":
        activity.noteActivity(event.event_type, event.sender);
        break;
      case "resync":
        catchUp();
        break;
      default:
        break;
    }
  };

  const sendSignal = useRealtimeSocket({
    onEvent: handleEvent,
    onReconnected: catchUp,
  });

  useEffect(() => {
    void syncOpenChat(selectedPeer);
  }, [selectedPeer, syncOpenChat]);

  useEffect(() => {
    const handleVisible = () => {
      if (document.visibilityState === "visible") void syncOpenChat(selectedPeerRef.current);
    };
    document.addEventListener("visibilitychange", handleVisible);
    return () => document.removeEventListener("visibilitychange", handleVisible);
  }, [syncOpenChat]);

  const sendTypingSignal = useCallback(
    (peer: string) => {
      const now = Date.now();
      if (now - lastTypingSentRef.current < TYPING_SIGNAL_INTERVAL_MS) return;
      lastTypingSentRef.current = now;
      sendSignal("typing", peer);
    },
    [sendSignal],
  );
  const sendRecordingSignal = useCallback(
    (peer: string) => sendSignal("recording_voice", peer),
    [sendSignal],
  );

  /** Сообщение сразу появляется в ленте и в списке чатов. */
  const beginSending = useCallback(
    (peer: string, message: ClientDecryptedMessageItem) => {
      appendPending(peer, message);
      noteSending(peer, message);
    },
    [appendPending, noteSending],
  );
  const finishSending = useCallback(
    (peer: string, messageId: string) => {
      void confirmPending(peer, messageId);
      scheduleRefresh();
    },
    [confirmPending, scheduleRefresh],
  );
  const failSending = useCallback(
    (peer: string, messageId: string, reason: string) => {
      removeMessage(peer, messageId);
      forgetSending(peer);
      onError(reason);
    },
    [forgetSending, onError, removeMessage],
  );

  return {
    chatList,
    history,
    activity,
    sendTypingSignal,
    sendRecordingSignal,
    sending: { beginSending, finishSending, failSending },
  };
}

export type ChatSync = ReturnType<typeof useRealtimeChatSync>;
export type MessageSending = ChatSync["sending"];

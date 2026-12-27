import { useCallback, useEffect, useRef } from "react";
import { markChatRead, syncPrivateData } from "../../lib/chatApi";
import { forgetScanned } from "../../lib/chatSearch";
import type { ClientWireWsEvent } from "../../lib/protoWire";
import { useChatHistory } from "./useChatHistory";
import { useChatList } from "./useChatList";
import { useMessageSending } from "./useMessageSending";
import { useMissedUpdates } from "./useMissedUpdates";
import { usePeerActivity } from "./usePeerActivity";
import { useRealtimeSocket } from "./useRealtimeSocket";

const TYPING_SIGNAL_INTERVAL_MS = 1_200;

export interface RealtimeChatSyncParams {
  activeUsername: string;
  selectedPeer: string;
  searchQuery: string;
  onError: (message: string) => void;
  /** Имя или устройства владельца изменились, возможно, с другого устройства. */
  onAccountChanged: () => void;
}

/** Связывает события сервера с открытым чатом и списком чатов. */
export function useRealtimeChatSync({
  activeUsername,
  selectedPeer,
  searchQuery,
  onError,
  onAccountChanged,
}: RealtimeChatSyncParams) {
  const catchUpRef = useRef<(isRepeat: boolean) => void>(() => undefined);
  const noteMissed = useMissedUpdates(() => catchUpRef.current(true));
  const chatList = useChatList(activeUsername, selectedPeer, searchQuery, noteMissed);
  const history = useChatHistory(activeUsername, selectedPeer, onError, noteMissed);
  const activity = usePeerActivity();
  const selectedPeerRef = useRef(selectedPeer);
  const lastTypingSentRef = useRef(0);
  selectedPeerRef.current = selectedPeer;

  const sending = useMessageSending(history, chatList, onError);
  const { markReadLocally, scheduleRefresh, updatePeer } = chatList;
  const { loadLatest } = history;

  /** Обновляет открытый чат. Прочитанным он становится, только если вкладка на виду. */
  const syncOpenChat = useCallback(
    async (peer: string, options: Parameters<typeof loadLatest>[1] = {}) => {
      const last = await loadLatest(peer, options);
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
  const catchUp = (isRepeat = false) => {
    forgetScanned(selectedPeerRef.current);
    scheduleRefresh();
    onAccountChanged();
    void syncPrivateData();
    void syncOpenChat(selectedPeerRef.current, { wholeFeed: true, isRepeat });
  };
  catchUpRef.current = catchUp;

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
        // Своё сообщение погасило надпись «печатает» у собеседника: следующий сигнал нужен сразу
        if (event.sender === activeUsername) lastTypingSentRef.current = 0;
        if (isOpenChat) void syncOpenChat(other);
        scheduleRefresh();
        break;
      case "message_changed":
        forgetScanned(other);
        if (isOpenChat) void syncOpenChat(other, { wholeFeed: true });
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
      case "profile_changed":
        if (event.sender === activeUsername) onAccountChanged();
        else scheduleRefresh();
        break;
      case "devices_changed":
        onAccountChanged();
        break;
      case "private_data_changed":
        void syncPrivateData(event.wire_bytes_len);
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
    onReconnected: () => catchUp(),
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
      // В «Избранном» надпись «печатает» человек показал бы самому себе
      if (peer === activeUsername) return;
      const now = Date.now();
      if (now - lastTypingSentRef.current < TYPING_SIGNAL_INTERVAL_MS) return;
      lastTypingSentRef.current = now;
      sendSignal("typing", peer);
    },
    [activeUsername, sendSignal],
  );
  const sendRecordingSignal = useCallback(
    (peer: string) => {
      if (peer !== activeUsername) sendSignal("recording_voice", peer);
    },
    [activeUsername, sendSignal],
  );

  return {
    chatList,
    history,
    activity,
    sendTypingSignal,
    sendRecordingSignal,
    sending,
  };
}

export type ChatSync = ReturnType<typeof useRealtimeChatSync>;

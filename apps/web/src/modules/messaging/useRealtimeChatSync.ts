import { useCallback, useEffect, useRef, useState } from "react";
import {
  callClientWireProtobuf,
  ClientWireOp,
  decodeWsProtoEvent,
  encodeWsProtoEvent,
  type ClientDecryptedMessageItem,
  type ClientDirectoryPeer,
} from "../../lib/protoWire";
import {
  formatMessageSummaryLabel,
  type PeerChatSummary,
} from "./chatFormatters";

export function useRealtimeChatSync(
  activeUsername: string,
  selectedPeer: string,
  searchQuery: string,
  onLogout?: () => void
) {
  const [directoryPeers, setDirectoryPeers] = useState<ClientDirectoryPeer[]>(
    []
  );
  const [activeChatPeers, setActiveChatPeers] = useState<string[]>([]);
  const [chatSummaries, setChatSummaries] = useState<
    Record<string, PeerChatSummary>
  >({});
  const [isInitialChatsLoaded, setIsInitialChatsLoaded] =
    useState<boolean>(false);
  const [messages, setMessages] = useState<ClientDecryptedMessageItem[]>([]);
  const [peerTyping, setPeerTyping] = useState<Record<string, number>>({});
  const [peerRecordingVoice, setPeerRecordingVoice] = useState<
    Record<string, number>
  >({});
  const [unreadByPeer, setUnreadByPeer] = useState<Record<string, number>>({});

  const wsRef = useRef<WebSocket | null>(null);
  const activeUserRef = useRef<string>(activeUsername);
  const selectedPeerRef = useRef<string>(selectedPeer);
  const lastTypingSentRef = useRef<number>(0);

  activeUserRef.current = activeUsername;
  selectedPeerRef.current = selectedPeer;

  const syncPeerSummaries = useCallback(async (peers: ClientDirectoryPeer[]) => {
    const caller = activeUserRef.current;
    if (!caller) return;
    const nextSummaries: Record<string, PeerChatSummary> = {};
    const peersWithHistory: string[] = [];

    await Promise.all(
      peers
        .filter((p) => p.username !== caller)
        .map(async (p) => {
          try {
            const hist = await callClientWireProtobuf({
              op: ClientWireOp.FetchChatHistory,
              caller_username: caller,
              peer_username: p.username,
            });
            if (hist.ok && hist.messages.length > 0) {
              const last = hist.messages[hist.messages.length - 1];
              nextSummaries[p.username] = {
                lastText: formatMessageSummaryLabel(last),
                timestampMs: last.timestamp_ms,
                isMine: last.sender_username === caller,
                isReadByPeer: last.is_read_by_peer,
              };
              peersWithHistory.push(p.username);
            }
          } catch {
            // Пропускаем
          }
        })
    );

    setChatSummaries((prev) => ({ ...prev, ...nextSummaries }));
    if (peersWithHistory.length > 0) {
      setActiveChatPeers((prev) => {
        const merged = new Set([...prev, ...peersWithHistory]);
        return Array.from(merged);
      });
    }
  }, []);

  const loadDirectoryPeers = useCallback(
    async (query: string) => {
      try {
        const resp = await callClientWireProtobuf({
          op: ClientWireOp.SearchDirectory,
          caller_username: activeUserRef.current,
          search_query: query,
        });
        if (resp.ok) {
          const others = resp.peers.filter(
            (p) => p.username !== activeUserRef.current
          );
          await syncPeerSummaries(others);
          setDirectoryPeers(others);
        } else if (resp.error_message.includes("не найден")) {
          onLogout?.();
        }
      } catch {
        // Сетевой сбой
      } finally {
        setIsInitialChatsLoaded(true);
      }
    },
    [onLogout, syncPeerSummaries]
  );

  const loadChatHistory = useCallback(
    async (peerUsername: string, shouldMarkRead = true) => {
      if (!peerUsername || !activeUserRef.current) return;
      try {
        const resp = await callClientWireProtobuf({
          op: ClientWireOp.FetchChatHistory,
          caller_username: activeUserRef.current,
          peer_username: peerUsername,
        });
        if (resp.ok) {
          setMessages(resp.messages);
          let hasIncomingFromPeer = false;
          if (resp.messages.length > 0) {
            const last = resp.messages[resp.messages.length - 1];
            hasIncomingFromPeer =
              last.sender_username !== activeUserRef.current;
            setChatSummaries((prev) => ({
              ...prev,
              [peerUsername]: {
                lastText: formatMessageSummaryLabel(last),
                timestampMs: last.timestamp_ms,
                isMine: last.sender_username === activeUserRef.current,
                isReadByPeer: last.is_read_by_peer,
              },
            }));
          }
          if (shouldMarkRead && hasIncomingFromPeer) {
            void callClientWireProtobuf({
              op: ClientWireOp.MarkChatRead,
              caller_username: activeUserRef.current,
              peer_username: peerUsername,
            });
          }
          setUnreadByPeer((prev) => {
            if (!prev[peerUsername]) return prev;
            const next = { ...prev };
            delete next[peerUsername];
            return next;
          });
        }
      } catch {
        // Игнорируем
      }
    },
    []
  );

  useEffect(() => {
    void loadDirectoryPeers(searchQuery);
  }, [activeUsername, loadDirectoryPeers, searchQuery]);

  useEffect(() => {
    let alive = true;
    let reconnectTimer: number | undefined;

    const connectWs = () => {
      if (!alive) return;
      const proto = window.location.protocol === "https:" ? "wss:" : "ws:";
      const ws = new WebSocket(`${proto}//${window.location.host}/ws`);
      ws.binaryType = "arraybuffer";
      wsRef.current = ws;

      ws.onopen = () => {
        if (!alive) return;
        const hello = encodeWsProtoEvent({
          event_type: "presence_online",
          sender: activeUserRef.current,
          recipient: "online",
          wire_bytes_len: 0,
          timestamp_ms: Date.now(),
        });
        ws.send(hello);
      };

      ws.onmessage = (event) => {
        if (!alive || !(event.data instanceof ArrayBuffer)) return;
        const ev = decodeWsProtoEvent(event.data);
        if (!ev) return;

        if (ev.event_type === "presence_changed") {
          const isNowOnline = ev.recipient === "online";
          setDirectoryPeers((prev) =>
            prev.map((p) =>
              p.username === ev.sender
                ? {
                    ...p,
                    is_online: isNowOnline,
                    last_seen_ms: ev.timestamp_ms || Date.now(),
                  }
                : p
            )
          );
          return;
        }

        if (ev.event_type === "new_message") {
          const currentActive = activeUserRef.current;
          const currentPeer = selectedPeerRef.current;
          const otherParty =
            ev.sender === currentActive ? ev.recipient : ev.sender;

          if (ev.sender === currentActive || ev.recipient === currentActive) {
            setActiveChatPeers((prev) =>
              prev.includes(otherParty) ? prev : [otherParty, ...prev]
            );
          }

          if (
            (ev.sender === currentPeer && ev.recipient === currentActive) ||
            (ev.sender === currentActive && ev.recipient === currentPeer)
          ) {
            void loadChatHistory(currentPeer, ev.sender === currentPeer);
          } else if (ev.recipient === currentActive) {
            setUnreadByPeer((prev) => ({
              ...prev,
              [ev.sender]: (prev[ev.sender] ?? 0) + 1,
            }));
            void syncPeerSummaries([
              {
                username: ev.sender,
                display_name: ev.sender,
                key_version: 1,
                transparency_seq: 1,
                ed25519_pub_hex_short: "",
                x25519_pub_hex_short: "",
                device_number: 1,
                vault_version: 1,
                is_online: true,
                last_seen_ms: Date.now(),
              },
            ]);
          }
        } else if (ev.event_type === "read_receipt") {
          const currentPeer = selectedPeerRef.current;
          if (ev.sender === currentPeer || ev.recipient === currentPeer) {
            void loadChatHistory(currentPeer, false);
          }
        } else if (
          ev.event_type === "user_registered" ||
          ev.event_type === "directory_updated"
        ) {
          void loadDirectoryPeers(searchQuery);
        } else if (ev.event_type === "typing") {
          if (ev.recipient === activeUserRef.current) {
            setPeerTyping((prev) => ({
              ...prev,
              [ev.sender]: Date.now(),
            }));
          }
        } else if (ev.event_type === "recording_voice") {
          if (ev.recipient === activeUserRef.current) {
            setPeerRecordingVoice((prev) => ({
              ...prev,
              [ev.sender]: Date.now(),
            }));
          }
        }
      };

      ws.onclose = () => {
        if (!alive) return;
        reconnectTimer = window.setTimeout(connectWs, 1800);
      };
    };

    connectWs();

    const typingCleanup = window.setInterval(() => {
      const now = Date.now();
      setPeerTyping((prev) => {
        let changed = false;
        const next: Record<string, number> = {};
        for (const [k, ts] of Object.entries(prev)) {
          if (now - ts < 3000) {
            next[k] = ts;
          } else {
            changed = true;
          }
        }
        return changed ? next : prev;
      });
      setPeerRecordingVoice((prev) => {
        let changed = false;
        const next: Record<string, number> = {};
        for (const [k, ts] of Object.entries(prev)) {
          if (now - ts < 3200) {
            next[k] = ts;
          } else {
            changed = true;
          }
        }
        return changed ? next : prev;
      });
    }, 1000);

    return () => {
      alive = false;
      if (reconnectTimer) window.clearTimeout(reconnectTimer);
      window.clearInterval(typingCleanup);
      wsRef.current?.close();
    };
  }, [loadChatHistory, loadDirectoryPeers, searchQuery]);

  const sendWsTypingSignal = useCallback((peer: string, textLen: number) => {
    const now = Date.now();
    if (
      wsRef.current &&
      wsRef.current.readyState === WebSocket.OPEN &&
      peer &&
      now - lastTypingSentRef.current > 1200
    ) {
      lastTypingSentRef.current = now;
      const frame = encodeWsProtoEvent({
        event_type: "typing",
        sender: activeUserRef.current,
        recipient: peer,
        wire_bytes_len: textLen,
        timestamp_ms: now,
      });
      wsRef.current.send(frame);
    }
  }, []);

  const sendWsRecordingVoiceSignal = useCallback((peerUsername: string) => {
    if (
      wsRef.current &&
      wsRef.current.readyState === WebSocket.OPEN &&
      peerUsername
    ) {
      const frame = encodeWsProtoEvent({
        event_type: "recording_voice",
        sender: activeUserRef.current,
        recipient: peerUsername,
        wire_bytes_len: 0,
        timestamp_ms: Date.now(),
      });
      wsRef.current.send(frame);
    }
  }, []);

  return {
    directoryPeers,
    activeChatPeers,
    setActiveChatPeers,
    chatSummaries,
    setChatSummaries,
    isInitialChatsLoaded,
    messages,
    setMessages,
    peerTyping,
    peerRecordingVoice,
    unreadByPeer,
    loadChatHistory,
    sendWsTypingSignal,
    sendWsRecordingVoiceSignal,
  };
}

import React, { useCallback, useEffect, useRef, useState } from "react";
import { AnimatePresence, motion } from "framer-motion";
import {
  Calendar,
  Check,
  CheckCheck,
  ChevronDown,
  ChevronUp,
  Copy,
  Mic,
  MoreVertical,
  Pencil,
  Phone,
  Reply,
  Search,
  Trash2,
  X,
} from "lucide-react";
import { type WallpaperVariant } from "./TelegramPatternWallpapers";
import {
  formatVoiceDurationShort,
  LIVE_SAMPLE_INTERVAL_MS,
  pickSupportedVoiceMimeType,
  quantizeWaveformTo64Bars,
  TopVoiceMediaPlayerBar,
  VoiceMessageBubblePlayer,
  VoiceRecorderControls,
  type LiveWaveformSample,
} from "./VoiceAudioComponents";
import {
  callClientWireProtobuf,
  ClientWireOp,
  decodeWsProtoEvent,
  encodeWsProtoEvent,
  generateVoiceMediaIdHex,
  VOICE_CHUNK_SIZE_BYTES,
  type ClientDecryptedMessageItem,
  type ClientDirectoryPeer,
} from "../lib/protoWire";
import { cn } from "../lib/utils";
import emptyChatsMascotUrl from "../assets/empty-chats-mascot.jpg";
import chatWallpaperMutedUrl from "../assets/chat-wallpaper-muted.jpg";

interface MessengerWorkspaceProps {
  activeUsername: string;
  theme: "dark" | "light";
  wallpaper?: WallpaperVariant;
  onChangeWallpaper?: (w: WallpaperVariant) => void;
  onToggleTheme?: (e: React.MouseEvent<HTMLButtonElement>) => void;
  onSwitchAccount?: (username: string) => void;
  onLogout?: () => void;
}

interface PeerChatSummary {
  lastText: string;
  timestampMs: number;
  isMine: boolean;
  isReadByPeer: boolean;
}

interface MessageContextMenuState {
  x: number;
  y: number;
  message: ClientDecryptedMessageItem;
}

interface ActiveVoiceRecordingSession {
  mediaId: string;
  peer: string;
  mimeType: string;
  stream: MediaStream;
  audioCtx: AudioContext;
  analyser: AnalyserNode;
  recorder: MediaRecorder;
  rawChunks: Uint8Array[];
  pendingQueue: Uint8Array;
  nextChunkIndex: number;
  uploadChain: Promise<void>;
  accumulatedMs: number;
  segmentStartPerfMs: number;
  rawWaveformSamples: LiveWaveformSample[];
  smoothedAmp: number;
  rafId: number;
  lastBarSamplePerfMs: number;
  lastWsSignalMs: number;
  aborted: boolean;
}

function formatMessageSummaryLabel(msg: ClientDecryptedMessageItem): string {
  if (msg.voice_media_id) {
    return `🎤 Голосовое сообщение (${formatVoiceDurationShort(msg.voice_duration_ms ?? 0)})`;
  }
  return msg.decrypted_text;
}

function concatUint8Arrays(a: Uint8Array, b: Uint8Array): Uint8Array {
  if (a.length === 0) return b;
  if (b.length === 0) return a;
  const merged = new Uint8Array(a.length + b.length);
  merged.set(a, 0);
  merged.set(b, a.length);
  return merged;
}

const AVATAR_GRADIENTS = [
  "from-sky-500 to-blue-600",
  "from-violet-500 to-purple-600",
  "from-emerald-500 to-teal-600",
  "from-rose-500 to-pink-600",
  "from-amber-500 to-orange-600",
  "from-indigo-500 to-blue-700",
];

function avatarGradientFor(username: string): string {
  let hash = 0;
  for (let i = 0; i < username.length; i++) {
    hash = Math.trunc(hash * 31 + (username.codePointAt(i) ?? 0)) % 1000003;
  }
  return AVATAR_GRADIENTS[Math.abs(hash) % AVATAR_GRADIENTS.length];
}

const GROUP_WINDOW_MS = 5 * 60 * 1000;

function isSameCalendarDay(tsA: number, tsB: number): boolean {
  if (!tsA || !tsB) return false;
  const a = new Date(tsA);
  const b = new Date(tsB);
  return (
    a.getFullYear() === b.getFullYear() &&
    a.getMonth() === b.getMonth() &&
    a.getDate() === b.getDate()
  );
}

function formatDateSeparatorLabel(tsMs: number): string {
  if (!tsMs) return "Сегодня";
  const target = new Date(tsMs);
  const now = new Date();
  if (isSameCalendarDay(tsMs, now.getTime())) {
    return "Сегодня";
  }
  const yesterday = new Date(now);
  yesterday.setDate(now.getDate() - 1);
  if (isSameCalendarDay(tsMs, yesterday.getTime())) {
    return "Вчера";
  }
  const sameYear = target.getFullYear() === now.getFullYear();
  return target.toLocaleDateString(
    "ru-RU",
    sameYear
      ? { day: "numeric", month: "long" }
      : { day: "numeric", month: "long", year: "numeric" }
  );
}

function isGroupedWithAdjacent(
  a: ClientDecryptedMessageItem | undefined,
  b: ClientDecryptedMessageItem | undefined
): boolean {
  if (!a || !b) return false;
  if (a.sender_username !== b.sender_username) return false;
  if (!isSameCalendarDay(a.timestamp_ms, b.timestamp_ms)) return false;
  return Math.abs(b.timestamp_ms - a.timestamp_ms) <= GROUP_WINDOW_MS;
}

function getBubbleShapeClasses(
  isMine: boolean,
  isFirstInGroup: boolean,
  isLastInGroup: boolean
): string {
  if (isMine) {
    const topRight = isFirstInGroup ? "rounded-tr-[18px]" : "rounded-tr-[6px]";
    const bottomRight = isLastInGroup ? "rounded-br-[4px]" : "rounded-br-[6px]";
    return `rounded-l-[18px] ${topRight} ${bottomRight}`;
  }
  const topLeft = isFirstInGroup ? "rounded-tl-[18px]" : "rounded-tl-[6px]";
  const bottomLeft = isLastInGroup ? "rounded-bl-[4px]" : "rounded-bl-[6px]";
  return `rounded-r-[18px] ${topLeft} ${bottomLeft}`;
}

function getReplyQuoteClasses(isMine: boolean, isDark: boolean): string {
  if (isMine) {
    return "border-sky-300 bg-sky-950/35 hover:bg-sky-950/50";
  }
  if (isDark) {
    return "border-sky-400 bg-zinc-800/70 hover:bg-zinc-800";
  }
  return "border-sky-500 bg-sky-50 hover:bg-sky-100/80";
}

function formatSearchResultDate(tsMs: number): string {
  if (!tsMs) return "";
  const now = new Date();
  if (isSameCalendarDay(tsMs, now.getTime())) {
    return new Date(tsMs).toLocaleTimeString("ru-RU", {
      hour: "2-digit",
      minute: "2-digit",
    });
  }
  const d = new Date(tsMs);
  const sameYear = d.getFullYear() === now.getFullYear();
  return d.toLocaleDateString(
    "ru-RU",
    sameYear
      ? { day: "numeric", month: "short" }
      : { day: "numeric", month: "short", year: "2-digit" }
  );
}

function renderHighlightedSnippet(text: string, query: string): React.ReactNode {
  const clean = query.trim();
  if (!clean) return text;
  const lowerText = text.toLowerCase();
  const lowerQuery = clean.toLowerCase();
  const idx = lowerText.indexOf(lowerQuery);
  if (idx === -1) return text;
  const start = Math.max(0, idx - 24);
  const prefix = start > 0 ? "…" : "";
  const before = text.slice(start, idx);
  const match = text.slice(idx, idx + clean.length);
  const after = text.slice(idx + clean.length);
  return (
    <>
      {prefix}
      {before}
      <span className="font-semibold text-sky-400">{match}</span>
      {after}
    </>
  );
}

const MONTH_NAMES_RU = [
  "Январь",
  "Февраль",
  "Март",
  "Апрель",
  "Май",
  "Июнь",
  "Июль",
  "Август",
  "Сентябрь",
  "Октябрь",
  "Ноябрь",
  "Декабрь",
];

function buildCalendarDays(year: number, month: number): Array<Date | null> {
  const firstDay = new Date(year, month, 1);
  const daysInMonth = new Date(year, month + 1, 0).getDate();
  const startOffset = (firstDay.getDay() + 6) % 7; // Monday = 0
  const cells: Array<Date | null> = [];
  for (let i = 0; i < startOffset; i++) {
    cells.push(null);
  }
  for (let d = 1; d <= daysInMonth; d++) {
    cells.push(new Date(year, month, d));
  }
  return cells;
}

function getCalendarDayCellClasses(
  isSelectedBoundary: boolean,
  inRange: boolean,
  isWeekend: boolean,
  isDark: boolean
): string {
  if (isSelectedBoundary) {
    return "bg-sky-500 text-white shadow-sm";
  }
  if (inRange) {
    return "bg-sky-500/20 text-sky-300";
  }
  if (isWeekend) {
    return "text-rose-400/85 hover:bg-white/[0.07]";
  }
  if (isDark) {
    return "text-zinc-200 hover:bg-white/[0.07]";
  }
  return "text-zinc-800 hover:bg-zinc-100";
}

function getSearchRowHoverClasses(
  isActiveMatch: boolean,
  isDark: boolean
): string {
  if (isActiveMatch) {
    return "text-inherit";
  }
  if (isDark) {
    return "hover:bg-white/[0.05]";
  }
  return "hover:bg-zinc-100/90";
}

function mergeMessagesChronologically(
  existing: ClientDecryptedMessageItem[],
  incoming: ClientDecryptedMessageItem[]
): ClientDecryptedMessageItem[] {
  const byKey = new Map<string, ClientDecryptedMessageItem>();
  for (const m of existing) {
    byKey.set(`${m.message_id_short}-${m.ratchet_step}`, m);
  }
  for (const m of incoming) {
    byKey.set(`${m.message_id_short}-${m.ratchet_step}`, m);
  }
  return Array.from(byKey.values()).sort((a, b) => {
    if (a.timestamp_ms !== b.timestamp_ms) {
      return a.timestamp_ms - b.timestamp_ms;
    }
    return a.ratchet_step - b.ratchet_step;
  });
}

/**
 * Анимированный SVG-самолётик оригами:
 * при появлении кнопки раскладывает левое и правое крыло из центрального бумажного сгиба,
 * а при отправке — взлетает по диагонали вперёд.
 */
const OrigamiPaperPlaneIcon: React.FC = () => (
  <motion.svg
    width="20"
    height="20"
    viewBox="0 0 24 24"
    fill="none"
    xmlns="http://www.w3.org/2000/svg"
    className="shrink-0 overflow-visible"
    initial={{ scale: 0.45, rotate: -32, x: -4, y: 4 }}
    animate={{ scale: 1, rotate: 0, x: 0, y: 0 }}
    exit={{ scale: 0.55, x: 18, y: -18, opacity: 0 }}
    transition={{
      type: "spring",
      stiffness: 320,
      damping: 20,
      mass: 0.65,
    }}
  >
    {/* Внутренняя теневая складка фюзеляжа оригами */}
    <motion.path
      d="M21 3L9.6 14.4L12.1 20.2L15.2 16.1L21 3Z"
      fill="rgba(255,255,255,0.52)"
      initial={{ opacity: 0, scale: 0.3 }}
      animate={{ opacity: 1, scale: 1 }}
      transition={{ delay: 0.08, duration: 0.24, ease: "easeOut" }}
      style={{ transformOrigin: "14px 11px" }}
    />

    {/* Левое (верхнее) крыло — раскладывается вверх-влево из линии сгиба */}
    <motion.path
      d="M21 3L2.4 10.1L9.6 14.4L21 3Z"
      fill="rgba(255,255,255,0.96)"
      stroke="white"
      strokeWidth="1.15"
      strokeLinejoin="round"
      initial={{ rotate: 38, scaleY: 0.12, opacity: 0.15 }}
      animate={{ rotate: 0, scaleY: 1, opacity: 1 }}
      transition={{
        type: "spring",
        stiffness: 250,
        damping: 15,
        mass: 0.6,
        delay: 0.1,
      }}
      style={{ transformOrigin: "14px 10px" }}
    />

    {/* Правое (нижнее) крыло — раскладывается вниз-вправо из линии сгиба */}
    <motion.path
      d="M21 3L9.6 14.4L16.3 21.4L21 3Z"
      fill="rgba(255,255,255,0.82)"
      stroke="white"
      strokeWidth="1.15"
      strokeLinejoin="round"
      initial={{ rotate: -38, scaleX: 0.12, opacity: 0.15 }}
      animate={{ rotate: 0, scaleX: 1, opacity: 1 }}
      transition={{
        type: "spring",
        stiffness: 250,
        damping: 15,
        mass: 0.6,
        delay: 0.16,
      }}
      style={{ transformOrigin: "14px 10px" }}
    />

    {/* Центральный диагональный сгиб бумаги от хвоста к носу */}
    <motion.path
      d="M9.6 14.4L21 3"
      stroke="#0284c7"
      strokeWidth="1.35"
      strokeLinecap="round"
      initial={{ pathLength: 0, opacity: 0 }}
      animate={{ pathLength: 1, opacity: 0.85 }}
      transition={{ delay: 0.14, duration: 0.28, ease: "easeOut" }}
    />
  </motion.svg>
);

export const MessengerWorkspace: React.FC<MessengerWorkspaceProps> = ({
  activeUsername,
  theme,
  onLogout,
}) => {
  const isDark = theme === "dark";

  const [directoryPeers, setDirectoryPeers] = useState<ClientDirectoryPeer[]>([]);
  const [selectedPeer, setSelectedPeer] = useState<string>("");
  const [searchQuery, setSearchQuery] = useState<string>("");

  // Список личных чатов, в которых уже есть переписка или которые открыл пользователь
  const [activeChatPeers, setActiveChatPeers] = useState<string[]>([]);
  const [chatSummaries, setChatSummaries] = useState<Record<string, PeerChatSummary>>({});
  const [isInitialChatsLoaded, setIsInitialChatsLoaded] = useState<boolean>(false);

  const [messages, setMessages] = useState<ClientDecryptedMessageItem[]>([]);
  const [messageInput, setMessageInput] = useState<string>("");

  // Контекстное меню ПКМ по сообщению, модалка удаления как в ТГ, состояния Ответа (Reply) и Редактирования (Edit)
  const [contextMenu, setContextMenu] =
    useState<MessageContextMenuState | null>(null);
  const [deleteModalMessage, setDeleteModalMessage] =
    useState<ClientDecryptedMessageItem | null>(null);
  const [deleteForEveryone, setDeleteForEveryone] = useState<boolean>(true);
  const [replyingToMessage, setReplyingToMessage] =
    useState<ClientDecryptedMessageItem | null>(null);
  const [editingMessage, setEditingMessage] =
    useState<ClientDecryptedMessageItem | null>(null);
  const [highlightedMessageId, setHighlightedMessageId] = useState<string>("");
  const [copiedToastVisible, setCopiedToastVisible] = useState<boolean>(false);

  // Быстрый O(log N) поиск по переписке + календарь (день или период)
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
  const [appliedDateRange, setAppliedDateRange] = useState<{
    fromMs: number;
    toMs: number;
    label: string;
  } | null>(null);

  // Индикатор набора текста, записи голосового и непрочитанных сообщений (бинарный WebSocket)
  const [peerTyping, setPeerTyping] = useState<Record<string, number>>({});
  const [peerRecordingVoice, setPeerRecordingVoice] = useState<
    Record<string, number>
  >({});
  const [unreadByPeer, setUnreadByPeer] = useState<Record<string, number>>({});
  const [showScrollToBottom, setShowScrollToBottom] = useState<boolean>(false);
  const [unseenBelowCount, setUnseenBelowCount] = useState<number>(0);

  // Рекордер голосовых сообщений (живая HiDPI Canvas вейвформа, пауза/дозапись, предпрослушивание, потоковая загрузка чанков)
  const [voiceRecorderState, setVoiceRecorderState] = useState<
    "idle" | "recording" | "paused"
  >("idle");
  const [voiceElapsedMs, setVoiceElapsedMs] = useState<number>(0);
  const [voicePreviewUrl, setVoicePreviewUrl] = useState<string | null>(null);

  // Плеер голосовых сообщений (верхняя плавающая капсула + баббл в ленте)
  const [playingVoiceMediaId, setPlayingVoiceMediaId] = useState<string>("");
  const [isVoiceAudioPlaying, setIsVoiceAudioPlaying] =
    useState<boolean>(false);
  const [voicePlaybackProgress, setVoicePlaybackProgress] = useState<number>(0);
  const [voicePlaybackTimeMs, setVoicePlaybackTimeMs] = useState<number>(0);
  const [voicePlaybackRate, setVoicePlaybackRate] = useState<1 | 1.5 | 2>(1);
  const [voiceVolume, setVoiceVolume] = useState<number>(1);
  const [isVoiceMuted, setIsVoiceMuted] = useState<boolean>(false);
  const [loadingVoiceMediaId, setLoadingVoiceMediaId] = useState<string>("");
  const [loadingVoiceProgress, setLoadingVoiceProgress] = useState<number>(0);
  const [listenedVoiceIds, setListenedVoiceIds] = useState<
    Record<string, boolean>
  >({});

  const wsRef = useRef<WebSocket | null>(null);
  const selectedPeerRef = useRef<string>("");
  const activeUserRef = useRef<string>(activeUsername);
  const messagesRef = useRef<ClientDecryptedMessageItem[]>(messages);
  const messagesContainerRef = useRef<HTMLDivElement | null>(null);
  const messagesEndRef = useRef<HTMLDivElement | null>(null);
  const messageInputRef = useRef<HTMLInputElement | null>(null);
  const chatSearchInputRef = useRef<HTMLInputElement | null>(null);
  const searchSeqRef = useRef<number>(0);
  const suppressAutoScrollRef = useRef<boolean>(false);
  const isNearBottomRef = useRef<boolean>(true);
  const prevMessagesLenRef = useRef<number>(0);
  const prevLastMsgKeyRef = useRef<string>("");
  const highlightTimerRef = useRef<number | undefined>(undefined);
  const lastTypingSentRef = useRef<number>(0);
  const voiceRecordingSessionRef =
    useRef<ActiveVoiceRecordingSession | null>(null);
  const voiceLiveSamplesRef = useRef<LiveWaveformSample[]>([]);
  const voicePreviewUrlRef = useRef<string | null>(null);
  const voiceBlobUrlCacheRef = useRef<Map<string, string>>(new Map());
  const voicePlayerAudioRef = useRef<HTMLAudioElement | null>(null);
  const voicePlaybackRafRef = useRef<number>(0);
  const voicePlaybackRateRef = useRef<1 | 1.5 | 2>(1);
  const voiceVolumeRef = useRef<number>(1);
  const isVoiceMutedRef = useRef<boolean>(false);

  selectedPeerRef.current = selectedPeer;
  activeUserRef.current = activeUsername;
  messagesRef.current = messages;
  voicePlaybackRateRef.current = voicePlaybackRate;
  voiceVolumeRef.current = voiceVolume;
  isVoiceMutedRef.current = isVoiceMuted;

  // Параллельная подгрузка существующих переписок для формирования списка личных чатов без задержек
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

  // Поиск пользователей в каталоге `user-directory-svc` по бинарному Protobuf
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
        // Игнорируем ошибку сети
      } finally {
        setIsInitialChatsLoaded(true);
      }
    },
    [onLogout, syncPeerSummaries]
  );

  // Загрузка и расшифровка истории выбранного личного чата по бинарному Protobuf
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
        container.scrollHeight - container.clientHeight
      );
      const clampedTop = Math.max(0, Math.min(rawTargetTop, maxScroll));
      container.scrollTo({ top: clampedTop, behavior });
    },
    []
  );

  const findMessageBubbleElement = useCallback(
    (shortId: string, ratchetStep?: number): HTMLElement | null => {
      if (!shortId) return null;
      if (typeof ratchetStep === "number" && ratchetStep > 0) {
        const exact = document.getElementById(
          `msg-bubble-${shortId}-${ratchetStep}`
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
        `[data-msg-short="${escaped}"]`
      );
    },
    []
  );

  const pulseMessageHighlight = useCallback((highlightKey: string) => {
    if (highlightTimerRef.current) {
      window.clearTimeout(highlightTimerRef.current);
    }
    setHighlightedMessageId(highlightKey);
    highlightTimerRef.current = window.setTimeout(() => {
      setHighlightedMessageId((curr) =>
        curr === highlightKey ? "" : curr
      );
    }, 1850);
  }, []);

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

  // Если открылась плашка Ответа/Редактирования, поднимаем нижние сообщения над ней
  useEffect(() => {
    if ((replyingToMessage || editingMessage) && isNearBottomRef.current) {
      scrollToBottom("smooth");
    }
  }, [replyingToMessage, editingMessage, scrollToBottom]);

  useEffect(() => {
    void loadDirectoryPeers(searchQuery);
  }, [activeUsername, loadDirectoryPeers, searchQuery]);

  useEffect(() => {
    if (selectedPeer) {
      isNearBottomRef.current = true;
      suppressAutoScrollRef.current = false;
      prevMessagesLenRef.current = 0;
      prevLastMsgKeyRef.current = "";
      setShowScrollToBottom(false);
      setUnseenBelowCount(0);
      setContextMenu(null);
      setReplyingToMessage(null);
      setEditingMessage(null);
      setChatSearchOpen(false);
      setSearchDropdownOpen(true);
      setChatSearchQuery("");
      setChatSearchResults([]);
      setChatSearchHasMore(false);
      setChatSearchNextCursor("");
      setActiveSearchMatchIdx(-1);
      setAppliedDateRange(null);
      setCalendarOpen(false);
      void loadChatHistory(selectedPeer);
    }
  }, [selectedPeer, activeUsername, loadChatHistory]);

  // Закрытие контекстного меню ПКМ по клику вне меню, скроллу или клавише Escape
  useEffect(() => {
    const handleGlobalClick = () => {
      setContextMenu(null);
    };
    const handleKeyDown = (ev: KeyboardEvent) => {
      if (ev.key === "Escape") {
        if (calendarOpen) {
          setCalendarOpen(false);
        } else if (deleteModalMessage) {
          setDeleteModalMessage(null);
        } else if (contextMenu) {
          setContextMenu(null);
        } else if (chatSearchOpen && searchDropdownOpen && chatSearchResults.length > 0) {
          setSearchDropdownOpen(false);
        } else if (chatSearchOpen) {
          setChatSearchOpen(false);
          setSearchDropdownOpen(true);
          setChatSearchQuery("");
          setAppliedDateRange(null);
          setChatSearchResults([]);
        } else if (editingMessage) {
          setEditingMessage(null);
          setMessageInput("");
        } else if (replyingToMessage) {
          setReplyingToMessage(null);
        }
      }
    };
    window.addEventListener("click", handleGlobalClick);
    window.addEventListener("keydown", handleKeyDown);
    return () => {
      window.removeEventListener("click", handleGlobalClick);
      window.removeEventListener("keydown", handleKeyDown);
    };
  }, [
    calendarOpen,
    chatSearchOpen,
    chatSearchResults.length,
    contextMenu,
    deleteModalMessage,
    editingMessage,
    replyingToMessage,
    searchDropdownOpen,
  ]);

  // Мгновенный O(log N) поиск по сообщениям чата (текст + диапазон дат) с курсорной пагинацией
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
        // Мгновенный 0ms превью-поиск по уже загруженным сообщениям в памяти до ответа сервера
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

  const jumpToSearchResult = async (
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

    // Если сообщение старое и ещё не подгружено в окно — запрашиваем исторический срез вокруг него за O(log N) и сливаем без потери новых сообщений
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
  };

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
    setChatSearchOpen(false);
    setSearchDropdownOpen(true);
    setChatSearchQuery("");
    setAppliedDateRange(null);
    setChatSearchResults([]);
    setChatSearchHasMore(false);
    setChatSearchNextCursor("");
    setActiveSearchMatchIdx(-1);
    setCalendarOpen(false);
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

    // В режиме «День» сразу перескакиваем к сообщениям этого дня в ленте, не перекрывая чат выпадашкой; в режиме «Период» раскрываем список за период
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

  // Умная автопрокрутка: скроллит вниз ТОЛЬКО при первичном открытии чата, отправке нового сообщения или приходе нового сообщения снизу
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

  // Подключение бинарного WebSocket (`/ws`, `binaryType = "arraybuffer"`)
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
        if (!alive) return;
        if (event.data instanceof ArrayBuffer) {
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

            if (
              ev.sender === currentActive ||
              ev.recipient === currentActive
            ) {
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

  // Выбор собеседника из поиска или списка чатов
  const handleSelectChat = (peerUsername: string) => {
    setActiveChatPeers((prev) =>
      prev.includes(peerUsername) ? prev : [peerUsername, ...prev]
    );
    setSelectedPeer(peerUsername);
    if (searchQuery.trim()) {
      setSearchQuery("");
    }
  };

  const resolveSenderDisplayName = useCallback(
    (uname: string): string => {
      if (!uname) return "";
      if (uname === activeUsername) return "Вы";
      const found = directoryPeers.find((p) => p.username === uname);
      return found?.display_name || uname;
    },
    [activeUsername, directoryPeers]
  );

  // Открытие кастомного контекстного меню по правому клику (ПКМ) на баббл сообщения
  const handleMessageContextMenu = (
    e: React.MouseEvent,
    msg: ClientDecryptedMessageItem
  ) => {
    e.preventDefault();
    e.stopPropagation();
    const menuWidth = 196;
    const menuHeight = msg.sender_username === activeUsername ? 176 : 104;
    const clampedX = Math.max(
      16,
      Math.min(e.clientX, window.innerWidth - menuWidth - 16)
    );
    const clampedY = Math.max(
      16,
      Math.min(e.clientY, window.innerHeight - menuHeight - 16)
    );
    setContextMenu({
      x: clampedX,
      y: clampedY,
      message: msg,
    });
  };

  const handleStartReply = (msg: ClientDecryptedMessageItem) => {
    setContextMenu(null);
    setEditingMessage(null);
    setReplyingToMessage(msg);
    window.setTimeout(() => {
      messageInputRef.current?.focus();
    }, 10);
  };

  const handleCopyMessageText = (msg: ClientDecryptedMessageItem) => {
    setContextMenu(null);
    if (navigator.clipboard) {
      navigator.clipboard
        .writeText(msg.decrypted_text)
        .then(() => {
          setCopiedToastVisible(true);
          window.setTimeout(() => setCopiedToastVisible(false), 1800);
        })
        .catch(() => {});
    }
  };

  const handleStartEdit = (msg: ClientDecryptedMessageItem) => {
    setContextMenu(null);
    if (msg.sender_username !== activeUsername) return;
    setReplyingToMessage(null);
    setEditingMessage(msg);
    setMessageInput(msg.decrypted_text);
    window.setTimeout(() => {
      messageInputRef.current?.focus();
    }, 10);
  };

  const handleOpenDeleteModal = (msg: ClientDecryptedMessageItem) => {
    setContextMenu(null);
    setDeleteForEveryone(true);
    setDeleteModalMessage(msg);
  };

  const handleConfirmDeleteMessage = async () => {
    const msg = deleteModalMessage;
    const forEveryone = deleteForEveryone;
    setDeleteModalMessage(null);
    const peer = selectedPeer;
    if (!msg || !peer) return;

    if (replyingToMessage?.message_id_short === msg.message_id_short) {
      setReplyingToMessage(null);
    }
    if (editingMessage?.message_id_short === msg.message_id_short) {
      setEditingMessage(null);
      setMessageInput("");
    }

    // Оптимистичное удаление из ленты за 0 мс
    setMessages((prev) => {
      const filtered = prev.filter(
        (item) => item.message_id_short !== msg.message_id_short
      );
      const last = filtered[filtered.length - 1];
      setChatSummaries((prevSum) => ({
        ...prevSum,
        [peer]: {
          lastText: last ? formatMessageSummaryLabel(last) : "",
          timestampMs: last ? last.timestamp_ms : 0,
          isMine: last ? last.sender_username === activeUsername : false,
          isReadByPeer: last ? last.is_read_by_peer : false,
        },
      }));
      return filtered;
    });

    if (!msg.message_id_short.startsWith("opt-")) {
      const resp = await callClientWireProtobuf({
        op: ClientWireOp.DeleteChatMessage,
        caller_username: activeUsername,
        peer_username: peer,
        target_message_id_short: msg.message_id_short,
        delete_for_everyone: forEveryone,
      });
      if (resp.ok) {
        void loadChatHistory(peer, false);
      }
    }
  };

  const scrollToQuotedMessage = (targetShortId: string) => {
    if (!targetShortId) return;
    const el = findMessageBubbleElement(targetShortId);
    if (el) {
      scrollContainerToElement(el, "smooth");
      pulseMessageHighlight(targetShortId);
    }
  };

  // Мгновенная (0ms Optimistic UI) отправка или редактирование E2EE сообщения через бинарный Protobuf
  const handleSendMessage = async (e: React.FormEvent) => {
    e.preventDefault();
    const text = messageInput.trim();
    const peer = selectedPeer;
    if (!text || !peer) return;

    // Режим редактирования существующего сообщения
    if (editingMessage) {
      const targetMsg = editingMessage;
      setEditingMessage(null);
      setMessageInput("");

      setMessages((prev) =>
        prev.map((item) =>
          item.message_id_short === targetMsg.message_id_short
            ? { ...item, decrypted_text: text, is_edited: true }
            : item
        )
      );

      if (!targetMsg.message_id_short.startsWith("opt-")) {
        const editResp = await callClientWireProtobuf({
          op: ClientWireOp.EditChatMessage,
          caller_username: activeUsername,
          peer_username: peer,
          target_message_id_short: targetMsg.message_id_short,
          plaintext_message: text,
        });
        if (editResp.ok) {
          void loadChatHistory(peer, false);
        }
      }
      return;
    }

    const nowMs = Date.now();
    const currentReply = replyingToMessage;
    // 1. Мгновенно очищаем инпут и плашку цитаты (самолетик сразу улетает, капсула плавно сжимается)
    setMessageInput("");
    setReplyingToMessage(null);
    setActiveChatPeers((prev) => (prev.includes(peer) ? prev : [peer, ...prev]));

    const replyIdShort = currentReply?.message_id_short ?? "";
    const replySender = currentReply?.sender_username ?? "";
    const replyText = currentReply ? formatMessageSummaryLabel(currentReply) : "";

    // 2. Оптимистично добавляем сообщение в ленту чата и превью слева за 0 мс
    const optimisticId = `opt-${nowMs}`;
    setMessages((prev) => [
      ...prev,
      {
        sender_username: activeUsername,
        ratchet_step: prev.length + 1,
        message_id_short: optimisticId,
        timestamp_ms: nowMs,
        is_read_by_peer: false,
        decrypted_text: text,
        wire_bytes_len: text.length,
        nonce_hex: "",
        ciphertext_hex: "",
        signature_hex_short: "",
        reply_to_message_id_short: replyIdShort,
        reply_to_sender: replySender,
        reply_to_text: replyText,
        is_edited: false,
      },
    ]);
    setChatSummaries((prev) => ({
      ...prev,
      [peer]: {
        lastText: text,
        timestampMs: nowMs,
        isMine: true,
        isReadByPeer: false,
      },
    }));

    // 3. Отправляем бинарный Protobuf-конверт на шлюз
    const resp = await callClientWireProtobuf({
      op: ClientWireOp.SendChatMessage,
      caller_username: activeUsername,
      peer_username: peer,
      plaintext_message: text,
      reply_to_message_id_short: replyIdShort,
      reply_to_sender: replySender,
      reply_to_text: replyText,
    });
    if (resp.ok) {
      void loadChatHistory(peer, false);
    }
  };

  // Отправка бинарного кадра typing по WebSocket
  const handleInputTyping = (val: string) => {
    setMessageInput(val);
    const now = Date.now();
    if (
      wsRef.current &&
      wsRef.current.readyState === WebSocket.OPEN &&
      selectedPeer &&
      now - lastTypingSentRef.current > 1200
    ) {
      lastTypingSentRef.current = now;
      const frame = encodeWsProtoEvent({
        event_type: "typing",
        sender: activeUsername,
        recipient: selectedPeer,
        wire_bytes_len: val.length,
        timestamp_ms: now,
      });
      wsRef.current.send(frame);
    }
  };

  const activePeerObj = directoryPeers.find((p) => p.username === selectedPeer);

  const revokeVoicePreviewUrl = useCallback(() => {
    if (voicePreviewUrlRef.current) {
      URL.revokeObjectURL(voicePreviewUrlRef.current);
      voicePreviewUrlRef.current = null;
    }
    setVoicePreviewUrl(null);
  }, []);

  const teardownVoiceHardware = useCallback(
    (sess: ActiveVoiceRecordingSession | null) => {
      if (!sess) return;
      if (sess.rafId) {
        window.cancelAnimationFrame(sess.rafId);
      }
      sess.stream.getTracks().forEach((t) => t.stop());
      if (sess.audioCtx.state !== "closed") {
        void sess.audioCtx.close().catch(() => {});
      }
    },
    []
  );

  // Очистка микрофона и ObjectURL кэша при размонтировании или смене чата
  useEffect(() => {
    const urlCache = voiceBlobUrlCacheRef.current;
    return () => {
      const activeRec = voiceRecordingSessionRef.current;
      if (activeRec) {
        activeRec.aborted = true;
        teardownVoiceHardware(activeRec);
      }
      if (voicePlaybackRafRef.current) {
        window.cancelAnimationFrame(voicePlaybackRafRef.current);
      }
      if (voicePlayerAudioRef.current) {
        voicePlayerAudioRef.current.pause();
        voicePlayerAudioRef.current = null;
      }
      revokeVoicePreviewUrl();
      urlCache.forEach((u) => URL.revokeObjectURL(u));
      urlCache.clear();
    };
  }, [revokeVoicePreviewUrl, teardownVoiceHardware]);

  const handleCloseVoicePlayer = useCallback(() => {
    if (voicePlaybackRafRef.current) {
      window.cancelAnimationFrame(voicePlaybackRafRef.current);
      voicePlaybackRafRef.current = 0;
    }
    if (voicePlayerAudioRef.current) {
      voicePlayerAudioRef.current.pause();
      voicePlayerAudioRef.current = null;
    }
    setIsVoiceAudioPlaying(false);
    setVoicePlaybackProgress(0);
    setVoicePlaybackTimeMs(0);
    setPlayingVoiceMediaId("");
  }, []);

  const cancelVoiceRecording = useCallback(() => {
    const sess = voiceRecordingSessionRef.current;
    voiceRecordingSessionRef.current = null;
    voiceLiveSamplesRef.current = [];
    revokeVoicePreviewUrl();
    setVoiceRecorderState("idle");
    setVoiceElapsedMs(0);
    if (!sess) return;

    sess.aborted = true;
    try {
      if (sess.recorder.state !== "inactive") {
        sess.recorder.stop();
      }
    } catch {
      // Игнорируем
    }
    teardownVoiceHardware(sess);

    if (sess.nextChunkIndex > 0) {
      void callClientWireProtobuf({
        op: ClientWireOp.DiscardVoiceUpload,
        caller_username: activeUserRef.current,
        peer_username: sess.peer,
        voice_media_id: sess.mediaId,
      }).catch(() => {});
    }
  }, [revokeVoicePreviewUrl, teardownVoiceHardware]);

  useEffect(() => {
    if (voiceRecordingSessionRef.current) {
      cancelVoiceRecording();
    }
    handleCloseVoicePlayer();
  }, [selectedPeer, cancelVoiceRecording, handleCloseVoicePlayer]);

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

  const pumpPendingVoiceChunks = useCallback(
    (sess: ActiveVoiceRecordingSession, flushRemainder: boolean) => {
      while (
        !sess.aborted &&
        (sess.pendingQueue.length >= VOICE_CHUNK_SIZE_BYTES ||
          (flushRemainder && sess.pendingQueue.length > 0))
      ) {
        const takeLen = Math.min(
          VOICE_CHUNK_SIZE_BYTES,
          sess.pendingQueue.length
        );
        const slice = sess.pendingQueue.slice(0, takeLen);
        sess.pendingQueue = sess.pendingQueue.slice(takeLen);
        const chunkIdx = sess.nextChunkIndex;
        sess.nextChunkIndex += 1;

        sess.uploadChain = sess.uploadChain.then(async () => {
          if (sess.aborted) return;
          await callClientWireProtobuf({
            op: ClientWireOp.UploadVoiceChunk,
            caller_username: activeUserRef.current,
            peer_username: sess.peer,
            voice_media_id: sess.mediaId,
            voice_chunk_index: chunkIdx,
            voice_chunk_data: slice,
          });
        });
      }
    },
    []
  );

  const startVoiceWaveformLoop = useCallback(
    (sess: ActiveVoiceRecordingSession) => {
      const timeDomainBuf = new Uint8Array(sess.analyser.fftSize);
      const tick = () => {
        if (
          sess.aborted ||
          voiceRecordingSessionRef.current?.mediaId !== sess.mediaId
        ) {
          return;
        }
        const nowPerf = performance.now();
        if (sess.recorder.state === "recording") {
          const totalMs =
            sess.accumulatedMs + (nowPerf - sess.segmentStartPerfMs);
          setVoiceElapsedMs(totalMs);

          if (nowPerf - sess.lastBarSamplePerfMs >= LIVE_SAMPLE_INTERVAL_MS) {
            sess.lastBarSamplePerfMs = nowPerf;
            sess.analyser.getByteTimeDomainData(timeDomainBuf);
            let sumSq = 0;
            let peak = 0;
            for (let i = 0; i < timeDomainBuf.length; i++) {
              const centered = (timeDomainBuf[i] - 128) / 128;
              const abs = Math.abs(centered);
              sumSq += centered * centered;
              if (abs > peak) peak = abs;
            }
            const rms = Math.sqrt(sumSq / timeDomainBuf.length);
            const rawTarget = Math.min(1, rms * 2.5 + peak * 0.58);
            // Плавная огибающая атаки/спада (Attack/Release), чтобы столбики рисовали естественную речевую волну без дёрганья
            const alpha = rawTarget > sess.smoothedAmp ? 0.62 : 0.34;
            sess.smoothedAmp =
              sess.smoothedAmp + alpha * (rawTarget - sess.smoothedAmp);

            const sample: LiveWaveformSample = {
              amp: sess.smoothedAmp,
              bornPerfMs: nowPerf,
            };
            sess.rawWaveformSamples.push(sample);
            voiceLiveSamplesRef.current = sess.rawWaveformSamples;
          }

          const nowWall = Date.now();
          if (nowWall - sess.lastWsSignalMs >= 1600) {
            sess.lastWsSignalMs = nowWall;
            sendWsRecordingVoiceSignal(sess.peer);
          }
        }
        sess.rafId = window.requestAnimationFrame(tick);
      };
      sess.rafId = window.requestAnimationFrame(tick);
    },
    [sendWsRecordingVoiceSignal]
  );

  const handleStartVoiceRecording = async () => {
    const peer = selectedPeerRef.current;
    if (!peer || !navigator.mediaDevices?.getUserMedia) return;

    if (voicePlayerAudioRef.current) {
      voicePlayerAudioRef.current.pause();
      setIsVoiceAudioPlaying(false);
    }
    setEditingMessage(null);

    try {
      const stream = await navigator.mediaDevices.getUserMedia({
        audio: {
          echoCancellation: true,
          noiseSuppression: true,
          autoGainControl: true,
        },
      });
      const mimeType = pickSupportedVoiceMimeType();
      const audioCtx = new AudioContext();
      const sourceNode = audioCtx.createMediaStreamSource(stream);
      const analyser = audioCtx.createAnalyser();
      analyser.fftSize = 256;
      analyser.smoothingTimeConstant = 0.5;
      sourceNode.connect(analyser);

      const recorder = mimeType
        ? new MediaRecorder(stream, {
            mimeType,
            audioBitsPerSecond: 48_000,
          })
        : new MediaRecorder(stream);

      const nowPerf = performance.now();
      const sess: ActiveVoiceRecordingSession = {
        mediaId: generateVoiceMediaIdHex(),
        peer,
        mimeType: recorder.mimeType || mimeType || "audio/webm",
        stream,
        audioCtx,
        analyser,
        recorder,
        rawChunks: [],
        pendingQueue: new Uint8Array(0),
        nextChunkIndex: 0,
        uploadChain: Promise.resolve(),
        accumulatedMs: 0,
        segmentStartPerfMs: nowPerf,
        rawWaveformSamples: [],
        smoothedAmp: 0,
        rafId: 0,
        lastBarSamplePerfMs: nowPerf,
        lastWsSignalMs: Date.now(),
        aborted: false,
      };

      recorder.ondataavailable = (ev: BlobEvent) => {
        if (sess.aborted || ev.data.size === 0) return;
        void ev.data.arrayBuffer().then((buf) => {
          if (sess.aborted) return;
          const arr = new Uint8Array(buf);
          sess.rawChunks.push(arr);
          sess.pendingQueue = concatUint8Arrays(sess.pendingQueue, arr);
          pumpPendingVoiceChunks(sess, false);
        });
      };

      voiceRecordingSessionRef.current = sess;
      voiceLiveSamplesRef.current = sess.rawWaveformSamples;
      revokeVoicePreviewUrl();
      setVoiceElapsedMs(0);
      setVoiceRecorderState("recording");

      recorder.start(250);
      sendWsRecordingVoiceSignal(peer);
      startVoiceWaveformLoop(sess);
    } catch {
      // Пользователь отклонил доступ к микрофону или аудиоустройство недоступно
    }
  };

  const handlePauseVoiceRecording = () => {
    const sess = voiceRecordingSessionRef.current;
    if (!sess || sess.recorder.state !== "recording") return;
    sess.accumulatedMs += performance.now() - sess.segmentStartPerfMs;
    setVoiceElapsedMs(sess.accumulatedMs);
    sess.recorder.requestData();
    sess.recorder.pause();
    setVoiceRecorderState("paused");

    window.setTimeout(() => {
      if (sess.aborted || sess.rawChunks.length === 0) return;
      revokeVoicePreviewUrl();
      const blob = new Blob(sess.rawChunks as BlobPart[], {
        type: sess.mimeType,
      });
      const url = URL.createObjectURL(blob);
      voicePreviewUrlRef.current = url;
      setVoicePreviewUrl(url);
    }, 90);
  };

  const handleResumeVoiceRecording = () => {
    const sess = voiceRecordingSessionRef.current;
    if (!sess || sess.recorder.state !== "paused") return;
    revokeVoicePreviewUrl();
    sess.segmentStartPerfMs = performance.now();
    sess.recorder.resume();
    setVoiceRecorderState("recording");
    sendWsRecordingVoiceSignal(sess.peer);
  };

  const handleSendVoiceRecording = async () => {
    const sess = voiceRecordingSessionRef.current;
    if (!sess) return;
    voiceRecordingSessionRef.current = null;

    const finalElapsedMs =
      sess.recorder.state === "recording"
        ? sess.accumulatedMs + (performance.now() - sess.segmentStartPerfMs)
        : sess.accumulatedMs;
    const durationMs = Math.max(400, Math.round(finalElapsedMs));

    const stopDone = new Promise<void>((resolve) => {
      if (sess.recorder.state === "inactive") {
        resolve();
        return;
      }
      sess.recorder.addEventListener("stop", () => resolve(), { once: true });
      sess.recorder.stop();
    });

    await stopDone;
    await new Promise<void>((r) => window.setTimeout(r, 45));
    teardownVoiceHardware(sess);
    revokeVoicePreviewUrl();

    const capturedSamples = [...sess.rawWaveformSamples];
    voiceLiveSamplesRef.current = [];
    setVoiceRecorderState("idle");
    setVoiceElapsedMs(0);

    let totalBytes = 0;
    for (const part of sess.rawChunks) {
      totalBytes += part.length;
    }
    if (totalBytes === 0) return;

    const fullBlob = new Blob(sess.rawChunks as BlobPart[], {
      type: sess.mimeType,
    });
    const localObjUrl = URL.createObjectURL(fullBlob);
    voiceBlobUrlCacheRef.current.set(sess.mediaId, localObjUrl);
    setListenedVoiceIds((prev) => ({ ...prev, [sess.mediaId]: true }));

    const waveform64 = quantizeWaveformTo64Bars(capturedSamples);
    pumpPendingVoiceChunks(sess, true);
    const totalChunks = Math.max(1, sess.nextChunkIndex);

    const peer = sess.peer;
    const nowMs = Date.now();
    const currentReply = replyingToMessage;
    setReplyingToMessage(null);
    setActiveChatPeers((prev) => (prev.includes(peer) ? prev : [peer, ...prev]));

    const replyIdShort = currentReply?.message_id_short ?? "";
    const replySender = currentReply?.sender_username ?? "";
    const replyText = currentReply
      ? formatMessageSummaryLabel(currentReply)
      : "";
    const summaryLabel = `🎤 Голосовое сообщение (${formatVoiceDurationShort(durationMs)})`;

    setMessages((prev) => [
      ...prev,
      {
        sender_username: activeUsername,
        ratchet_step: prev.length + 1,
        message_id_short: `opt-${nowMs}`,
        timestamp_ms: nowMs,
        is_read_by_peer: false,
        decrypted_text: "🎤 Голосовое сообщение",
        wire_bytes_len: totalBytes,
        nonce_hex: "",
        ciphertext_hex: "",
        signature_hex_short: "",
        reply_to_message_id_short: replyIdShort,
        reply_to_sender: replySender,
        reply_to_text: replyText,
        is_edited: false,
        voice_media_id: sess.mediaId,
        voice_duration_ms: durationMs,
        voice_mime_type: sess.mimeType,
        voice_total_chunks: totalChunks,
        voice_total_bytes: totalBytes,
        voice_waveform: waveform64,
      },
    ]);
    setChatSummaries((prev) => ({
      ...prev,
      [peer]: {
        lastText: summaryLabel,
        timestampMs: nowMs,
        isMine: true,
        isReadByPeer: false,
      },
    }));

    await sess.uploadChain;
    const resp = await callClientWireProtobuf({
      op: ClientWireOp.SendChatMessage,
      caller_username: activeUsername,
      peer_username: peer,
      plaintext_message: "🎤 Голосовое сообщение",
      reply_to_message_id_short: replyIdShort,
      reply_to_sender: replySender,
      reply_to_text: replyText,
      voice_media_id: sess.mediaId,
      voice_duration_ms: durationMs,
      voice_mime_type: sess.mimeType,
      voice_total_chunks: totalChunks,
      voice_total_bytes: totalBytes,
      voice_waveform: waveform64,
    });
    if (resp.ok) {
      void loadChatHistory(peer, false);
    }
  };

  const ensureVoiceBlobUrlLoaded = useCallback(
    async (msg: ClientDecryptedMessageItem): Promise<string | null> => {
      const mediaId = msg.voice_media_id;
      const peer = selectedPeerRef.current;
      if (!mediaId || !peer) return null;

      const cached = voiceBlobUrlCacheRef.current.get(mediaId);
      if (cached) return cached;

      setLoadingVoiceMediaId(mediaId);
      setLoadingVoiceProgress(0.05);

      try {
        const expectedTotal = Math.max(1, msg.voice_total_chunks ?? 1);
        const collected: Uint8Array[] = [];
        let cursorIdx = 0;
        const BATCH_CHUNKS = 8;

        while (cursorIdx < 4096) {
          const resp = await callClientWireProtobuf({
            op: ClientWireOp.FetchVoiceChunks,
            caller_username: activeUserRef.current,
            peer_username: peer,
            voice_media_id: mediaId,
            voice_chunk_index: cursorIdx,
            limit: BATCH_CHUNKS,
          });
          if (!resp.ok || resp.voice_chunks.length === 0) {
            break;
          }
          collected.push(...resp.voice_chunks);
          cursorIdx += resp.voice_chunks.length;
          setLoadingVoiceProgress(Math.min(1, cursorIdx / expectedTotal));
          if (!resp.has_more) {
            break;
          }
        }

        if (collected.length === 0) {
          return null;
        }
        const blob = new Blob(collected as BlobPart[], {
          type: msg.voice_mime_type || "audio/webm",
        });
        const objUrl = URL.createObjectURL(blob);
        voiceBlobUrlCacheRef.current.set(mediaId, objUrl);
        return objUrl;
      } finally {
        setLoadingVoiceMediaId((curr) => (curr === mediaId ? "" : curr));
        setLoadingVoiceProgress(0);
      }
    },
    []
  );

  // Плавный 60/120 FPS цикл обновления прогресса проигрывания (вместо дёрганого 4Hz `ontimeupdate`)
  const startPlaybackProgressLoop = useCallback(
    (audio: HTMLAudioElement, fallbackDurMs: number) => {
      if (voicePlaybackRafRef.current) {
        window.cancelAnimationFrame(voicePlaybackRafRef.current);
      }
      const step = () => {
        if (voicePlayerAudioRef.current !== audio || audio.paused) {
          return;
        }
        const effectiveDurMs =
          Number.isFinite(audio.duration) && audio.duration > 0
            ? audio.duration * 1000
            : fallbackDurMs;
        const curMs = audio.currentTime * 1000;
        setVoicePlaybackTimeMs(curMs);
        setVoicePlaybackProgress(
          Math.min(1, curMs / Math.max(1, effectiveDurMs))
        );
        voicePlaybackRafRef.current = window.requestAnimationFrame(step);
      };
      voicePlaybackRafRef.current = window.requestAnimationFrame(step);
    },
    []
  );

  const playVoiceMessageInternal = useCallback(
    async (msg: ClientDecryptedMessageItem, initialRatio?: number) => {
      const mediaId = msg.voice_media_id;
      if (!mediaId) return;

      const fallbackDurMs = Math.max(400, msg.voice_duration_ms ?? 1000);

      if (
        playingVoiceMediaId === mediaId &&
        voicePlayerAudioRef.current &&
        typeof initialRatio !== "number"
      ) {
        const currentAudio = voicePlayerAudioRef.current;
        if (!currentAudio.paused) {
          currentAudio.pause();
          if (voicePlaybackRafRef.current) {
            window.cancelAnimationFrame(voicePlaybackRafRef.current);
          }
          setIsVoiceAudioPlaying(false);
        } else {
          currentAudio.playbackRate = voicePlaybackRateRef.current;
          currentAudio.volume = isVoiceMutedRef.current
            ? 0
            : voiceVolumeRef.current;
          await currentAudio.play().catch(() => {});
          setIsVoiceAudioPlaying(true);
          startPlaybackProgressLoop(currentAudio, fallbackDurMs);
        }
        return;
      }

      if (voicePlaybackRafRef.current) {
        window.cancelAnimationFrame(voicePlaybackRafRef.current);
      }
      if (voicePlayerAudioRef.current) {
        voicePlayerAudioRef.current.pause();
        voicePlayerAudioRef.current = null;
      }

      const blobUrl = await ensureVoiceBlobUrlLoaded(msg);
      if (!blobUrl) return;

      const audio = new Audio(blobUrl);
      audio.preservesPitch = true;
      audio.playbackRate = voicePlaybackRateRef.current;
      audio.volume = isVoiceMutedRef.current ? 0 : voiceVolumeRef.current;

      if (typeof initialRatio === "number") {
        audio.currentTime = (initialRatio * fallbackDurMs) / 1000;
        setVoicePlaybackProgress(initialRatio);
        setVoicePlaybackTimeMs(initialRatio * fallbackDurMs);
      } else {
        setVoicePlaybackProgress(0);
        setVoicePlaybackTimeMs(0);
      }

      audio.onended = () => {
        if (voicePlaybackRafRef.current) {
          window.cancelAnimationFrame(voicePlaybackRafRef.current);
        }
        // Ищем следующее голосовое сообщение подряд в чате
        const list = messagesRef.current;
        const currentIdx = list.findIndex(
          (item) => item.voice_media_id === mediaId
        );
        if (currentIdx >= 0) {
          for (let next = currentIdx + 1; next < list.length; next++) {
            if (list[next].voice_media_id) {
              void playVoiceMessageInternal(list[next]);
              return;
            }
          }
        }
        setIsVoiceAudioPlaying(false);
        setVoicePlaybackProgress(0);
        setVoicePlaybackTimeMs(0);
        setPlayingVoiceMediaId("");
      };

      voicePlayerAudioRef.current = audio;
      setPlayingVoiceMediaId(mediaId);
      setListenedVoiceIds((prev) => ({ ...prev, [mediaId]: true }));
      await audio.play().catch(() => {});
      setIsVoiceAudioPlaying(true);
      startPlaybackProgressLoop(audio, fallbackDurMs);
    },
    [ensureVoiceBlobUrlLoaded, playingVoiceMediaId, startPlaybackProgressLoop]
  );

  const handleSeekVoiceMessage = useCallback(
    (msg: ClientDecryptedMessageItem, ratio: number) => {
      const mediaId = msg.voice_media_id;
      if (!mediaId) return;
      const clamped = Math.max(0, Math.min(1, ratio));
      if (playingVoiceMediaId === mediaId && voicePlayerAudioRef.current) {
        const audio = voicePlayerAudioRef.current;
        const durSec =
          Number.isFinite(audio.duration) && audio.duration > 0
            ? audio.duration
            : Math.max(0.4, (msg.voice_duration_ms ?? 1000) / 1000);
        audio.currentTime = clamped * durSec;
        setVoicePlaybackProgress(clamped);
        setVoicePlaybackTimeMs(clamped * durSec * 1000);
      } else {
        void playVoiceMessageInternal(msg, clamped);
      }
    },
    [playVoiceMessageInternal, playingVoiceMediaId]
  );

  const handleCycleVoicePlaybackRate = useCallback(() => {
    setVoicePlaybackRate((prev) => {
      let nextRate: 1 | 1.5 | 2 = 1;
      if (prev === 1) {
        nextRate = 1.5;
      } else if (prev === 1.5) {
        nextRate = 2;
      }
      if (voicePlayerAudioRef.current) {
        voicePlayerAudioRef.current.playbackRate = nextRate;
      }
      return nextRate;
    });
  }, []);

  const handleToggleVoiceMute = useCallback(() => {
    setIsVoiceMuted((prev) => {
      const nextMuted = !prev;
      if (voicePlayerAudioRef.current) {
        voicePlayerAudioRef.current.volume = nextMuted
          ? 0
          : voiceVolumeRef.current;
      }
      return nextMuted;
    });
  }, []);

  const handleChangeVoiceVolume = useCallback((vol: number) => {
    const clamped = Math.max(0, Math.min(1, vol));
    setVoiceVolume(clamped);
    setIsVoiceMuted(clamped === 0);
    if (voicePlayerAudioRef.current) {
      voicePlayerAudioRef.current.volume = clamped;
    }
  }, []);

  const activePlayingVoiceMessage = playingVoiceMediaId
    ? messages.find((m) => m.voice_media_id === playingVoiceMediaId) ?? null
    : null;
  const allChatVoiceMessages = messages.filter((m) => Boolean(m.voice_media_id));
  const activeVoiceListIdx = activePlayingVoiceMessage
    ? allChatVoiceMessages.findIndex(
        (m) => m.voice_media_id === activePlayingVoiceMessage.voice_media_id
      )
    : -1;
  const hasPrevVoiceTrack = activeVoiceListIdx > 0;
  const hasNextVoiceTrack =
    activeVoiceListIdx >= 0 &&
    activeVoiceListIdx < allChatVoiceMessages.length - 1;

  const handleStepVoiceTrack = (dir: "prev" | "next") => {
    if (!activePlayingVoiceMessage) return;
    if (dir === "prev") {
      if (voicePlaybackTimeMs > 2200 && voicePlayerAudioRef.current) {
        voicePlayerAudioRef.current.currentTime = 0;
        setVoicePlaybackTimeMs(0);
        setVoicePlaybackProgress(0);
        return;
      }
      if (hasPrevVoiceTrack) {
        void playVoiceMessageInternal(
          allChatVoiceMessages[activeVoiceListIdx - 1]
        );
      }
      return;
    }
    if (hasNextVoiceTrack) {
      void playVoiceMessageInternal(
        allChatVoiceMessages[activeVoiceListIdx + 1]
      );
    }
  };

  const initials = (name: string) => {
    const parts = name.trim().split(/\s+/);
    if (parts.length >= 2) {
      return (parts[0][0] + parts[1][0]).toUpperCase();
    }
    return name.slice(0, 2).toUpperCase();
  };

  const formatShortTime = (ms: number) => {
    if (!ms) return "";
    const d = new Date(ms);
    return d.toLocaleTimeString("ru-RU", {
      hour: "2-digit",
      minute: "2-digit",
    });
  };

  // Когда пользователь вводит текст в «Поиск» — показываем найденных юзеров; иначе — только активные личные чаты
  const isSearching = searchQuery.trim().length > 0;
  const visibleChats = directoryPeers.filter((p) => {
    if (isSearching) {
      const q = searchQuery.trim().replace(/^@/, "").toLowerCase();
      return (
        p.username.toLowerCase().includes(q) ||
        p.display_name.toLowerCase().includes(q)
      );
    }
    return activeChatPeers.includes(p.username);
  });

  return (
    <div
      className={cn(
        "fixed inset-0 flex h-dvh w-full overflow-clip select-none gap-3",
        isDark ? "bg-[#09090b] text-zinc-100" : "bg-[#f2f2f7] text-zinc-900"
      )}
    >
      {/* Единый сплошной бесшовный фон на ВЕСЬ экран (под плавающей левой капсулой и правой областью) */}
      <div
        className="pointer-events-none fixed inset-0 z-0"
        style={{
          backgroundImage: `url(${chatWallpaperMutedUrl})`,
          backgroundSize: "cover",
          backgroundRepeat: "no-repeat",
          backgroundPosition: "center",
          opacity: isDark ? 0.94 : 0.12,
          filter: isDark ? "none" : "invert(1)",
        }}
      />

      {/* =====================================================================
          ЛЕВАЯ ПЛАВАЮЩАЯ КАПСУЛА-ОСТРОВ (как в Telegram Web на ПК, не прижата к краям)
          ===================================================================== */}
      <aside
        className={cn(
          "relative z-20 my-3 ml-3 flex h-[calc(100%-24px)] w-[380px] shrink-0 flex-col overflow-hidden rounded-[24px] border shadow-2xl backdrop-blur-xl",
          isDark
            ? "border-zinc-800/80 bg-[#15151b]/95"
            : "border-zinc-200/90 bg-white/95"
        )}
      >
        {/* Верхняя строка поиска внутри плавающего острова */}
        <div className="shrink-0 px-3 pt-3 pb-2.5">
          <div className="relative">
            <Search className="pointer-events-none absolute top-1/2 left-4 h-[18px] w-[18px] -translate-y-1/2 text-zinc-400" />
            <input
              type="text"
              value={searchQuery}
              onChange={(e) => setSearchQuery(e.target.value)}
              placeholder="Поиск"
              aria-label="Поиск"
              className={cn(
                "h-10 w-full rounded-full border pr-9 pl-11 text-[14.5px] outline-none transition-colors",
                isDark
                  ? "border-zinc-800/90 bg-[#202028] text-zinc-100 placeholder:text-zinc-400 focus:border-zinc-700"
                  : "border-zinc-200/80 bg-zinc-100 text-zinc-900 placeholder:text-zinc-400 focus:border-zinc-300 focus:bg-white"
              )}
            />
            {searchQuery && (
              <button
                type="button"
                onClick={() => setSearchQuery("")}
                className="absolute top-1/2 right-3.5 -translate-y-1/2 text-zinc-400 hover:text-zinc-200 cursor-pointer"
              >
                <X className="h-4 w-4" />
              </button>
            )}
          </div>
        </div>

        {/* Список личных чатов или пустое состояние с маскотами */}
        <div
          className={cn(
            "flex-1 px-3 pb-3",
            visibleChats.length === 0 ? "overflow-hidden" : "overflow-y-auto"
          )}
        >
          {visibleChats.length === 0 && isInitialChatsLoaded && (
            <div className="flex h-full flex-col items-center justify-center px-6 text-center">
              <motion.div
                initial={{ opacity: 0, scale: 0.96 }}
                animate={{ opacity: 1, scale: 1 }}
                transition={{ type: "spring", stiffness: 320, damping: 28 }}
                className="flex flex-col items-center"
              >
                <div className="relative mb-2 h-44 w-44 overflow-hidden rounded-3xl">
                  <img
                    src={emptyChatsMascotUrl}
                    alt="Нет сообщений"
                    draggable={false}
                    className={cn(
                      "h-full w-full object-contain",
                      isDark ? "mix-blend-lighten" : "rounded-3xl"
                    )}
                  />
                </div>
                <h3
                  className={cn(
                    "text-[15px] font-semibold",
                    isDark ? "text-zinc-200" : "text-zinc-800"
                  )}
                >
                  {isSearching ? "Ничего не найдено" : "Нет сообщений"}
                </h3>
                <p className="mt-1 text-xs text-zinc-500">
                  {isSearching
                    ? "Попробуйте другой запрос"
                    : "Начните переписку первым"}
                </p>
              </motion.div>
            </div>
          )}
          {visibleChats.length > 0 && (
            <div className="space-y-0.5 pt-0.5">
              {visibleChats.map((peer) => {
                const isSelected = peer.username === selectedPeer;
                const unread = unreadByPeer[peer.username] ?? 0;
                const isTyping = Boolean(peerTyping[peer.username]);
                const isRecVoice = Boolean(peerRecordingVoice[peer.username]);
                const summary = chatSummaries[peer.username];

                return (
                  <button
                    key={peer.username}
                    type="button"
                    onClick={() => handleSelectChat(peer.username)}
                    className={cn(
                      "flex w-full items-center gap-3 rounded-2xl px-3 py-2.5 text-left transition-colors cursor-pointer",
                      isSelected
                        ? "bg-[#2b5278] text-white"
                        : isDark
                          ? "text-zinc-200 hover:bg-zinc-800/45"
                          : "text-zinc-800 hover:bg-zinc-100"
                    )}
                  >
                    <div
                      className={cn(
                        "relative flex h-[52px] w-[52px] shrink-0 items-center justify-center rounded-full bg-gradient-to-br text-[16px] font-bold text-white shadow-xs",
                        avatarGradientFor(peer.username)
                      )}
                    >
                      {initials(peer.display_name || peer.username)}
                      {peer.is_online && (
                        <span
                          className={cn(
                            "absolute bottom-0 right-0 h-3.5 w-3.5 rounded-full border-2 bg-emerald-500",
                            isSelected
                              ? "border-[#2b5278]"
                              : isDark
                                ? "border-[#15151b]"
                                : "border-white"
                          )}
                        />
                      )}
                    </div>

                    <div className="min-w-0 flex-1">
                      <div className="flex items-center justify-between gap-2">
                        <span className="truncate text-[15.5px] font-semibold">
                          {peer.display_name}
                        </span>

                        <div className="flex shrink-0 items-center gap-1 text-[12px]">
                          {summary?.isMine &&
                            (summary.isReadByPeer ? (
                              <CheckCheck
                                className={cn(
                                  "h-4 w-4",
                                  isSelected ? "text-sky-200" : "text-sky-400"
                                )}
                              />
                            ) : (
                              <Check
                                className={cn(
                                  "h-4 w-4",
                                  isSelected ? "text-sky-200" : "text-zinc-500"
                                )}
                              />
                            ))}
                          {summary?.timestampMs ? (
                            <span
                              className={
                                isSelected ? "text-sky-100/80" : "text-zinc-500"
                              }
                            >
                              {formatShortTime(summary.timestampMs)}
                            </span>
                          ) : null}
                        </div>
                      </div>

                      <div className="mt-0.5 flex items-center justify-between gap-2">
                        {isRecVoice && (
                          <span
                            className={cn(
                              "truncate text-[14px] font-medium",
                              isSelected ? "text-sky-200" : "text-sky-400"
                            )}
                          >
                            записывает голосовое...
                          </span>
                        )}
                        {!isRecVoice && isTyping && (
                          <span
                            className={cn(
                              "truncate text-[14px] font-medium",
                              isSelected ? "text-sky-200" : "text-sky-400"
                            )}
                          >
                            печатает...
                          </span>
                        )}
                        {!isRecVoice && !isTyping && (
                          <span
                            className={cn(
                              "truncate text-[14px]",
                              isSelected ? "text-sky-100/85" : "text-zinc-500"
                            )}
                          >
                            {summary?.lastText
                              ? summary.lastText
                              : `@${peer.username}`}
                          </span>
                        )}

                        {unread > 0 && (
                          <span
                            className={cn(
                              "flex h-[22px] min-w-[22px] shrink-0 items-center justify-center rounded-full px-1.5 text-[12px] font-bold",
                              isSelected
                                ? "bg-white text-[#2b5278]"
                                : "bg-sky-500 text-white"
                            )}
                          >
                            {unread}
                          </span>
                        )}
                      </div>
                    </div>
                  </button>
                );
              })}
            </div>
          )}
        </div>
      </aside>

      {/* =====================================================================
          ПРАВАЯ ОБЛАСТЬ ЧАТА (поверх единого бесшовного фона)
          ===================================================================== */}
      <main className="relative z-10 flex h-full flex-1 flex-col overflow-clip">
        {!activePeerObj ? (
          <div className="relative z-10 flex flex-1 items-center justify-center p-6">
            <div
              className={cn(
                "rounded-full px-4 py-1.5 text-xs font-medium shadow-lg backdrop-blur-md",
                isDark
                  ? "bg-[#352942]/75 text-purple-100/90"
                  : "border border-zinc-200/90 bg-white/90 text-zinc-700"
              )}
            >
              Выберите, кому хотели бы написать
            </div>
          </div>
        ) : (
          <>
            {/* Верхняя область: плавающий аудиоплеер ГС (сверху) + капсула собеседника */}
            <header className="pointer-events-none absolute inset-x-0 top-3 z-30 flex flex-col items-center px-4">
              <AnimatePresence initial={false}>
                {activePlayingVoiceMessage && (
                  <TopVoiceMediaPlayerBar
                    isDark={isDark}
                    senderDisplayName={resolveSenderDisplayName(
                      activePlayingVoiceMessage.sender_username
                    )}
                    sentTimestampMs={activePlayingVoiceMessage.timestamp_ms}
                    currentTimeMs={voicePlaybackTimeMs}
                    playbackProgress={voicePlaybackProgress}
                    isPlaying={isVoiceAudioPlaying}
                    playbackRate={voicePlaybackRate}
                    volume={voiceVolume}
                    isMuted={isVoiceMuted}
                    hasPrevVoice={hasPrevVoiceTrack}
                    hasNextVoice={hasNextVoiceTrack}
                    onTogglePlay={() =>
                      void playVoiceMessageInternal(activePlayingVoiceMessage)
                    }
                    onPrevVoice={() => handleStepVoiceTrack("prev")}
                    onNextVoice={() => handleStepVoiceTrack("next")}
                    onCyclePlaybackRate={handleCycleVoicePlaybackRate}
                    onToggleMute={handleToggleVoiceMute}
                    onChangeVolume={handleChangeVoiceVolume}
                    onJumpToMessage={() =>
                      void jumpToSearchResult(
                        activePlayingVoiceMessage,
                        undefined,
                        true
                      )
                    }
                    onSeekRatio={(ratio) =>
                      handleSeekVoiceMessage(activePlayingVoiceMessage, ratio)
                    }
                    onClosePlayer={handleCloseVoicePlayer}
                  />
                )}
              </AnimatePresence>

              <motion.div
                layout="position"
                transition={{
                  layout: {
                    type: "spring",
                    stiffness: 450,
                    damping: 32,
                    mass: 0.62,
                  },
                }}
                className={cn(
                  "pointer-events-auto flex w-full max-w-[740px] items-center gap-3 overflow-hidden rounded-full border px-3.5 py-2 shadow-xl",
                  isDark
                    ? "border-zinc-800/90 bg-[#181820]"
                    : "border-zinc-200/90 bg-white"
                )}
              >
                {/* Постоянный аватар слева: в режиме поиска плавно откликается на клик для возврата */}
                <motion.button
                  type="button"
                  onClick={() => {
                    if (chatSearchOpen) {
                      handleCloseChatSearch();
                    }
                  }}
                  whileHover={chatSearchOpen ? { scale: 1.05 } : undefined}
                  whileTap={chatSearchOpen ? { scale: 0.92 } : undefined}
                  transition={{ type: "spring", stiffness: 460, damping: 26 }}
                  aria-label={
                    chatSearchOpen
                      ? "Закрыть поиск"
                      : activePeerObj.display_name
                  }
                  className={cn(
                    "relative flex h-10 w-10 shrink-0 items-center justify-center rounded-full bg-gradient-to-br text-sm font-bold text-white shadow-xs",
                    avatarGradientFor(activePeerObj.username),
                    chatSearchOpen ? "cursor-pointer" : "cursor-default"
                  )}
                >
                  {initials(
                    activePeerObj.display_name || activePeerObj.username
                  )}
                  <AnimatePresence initial={false}>
                    {!chatSearchOpen && activePeerObj.is_online && (
                      <motion.span
                        key="peer-online-dot"
                        initial={{ opacity: 0, scale: 0.4 }}
                        animate={{ opacity: 1, scale: 1 }}
                        exit={{ opacity: 0, scale: 0.4 }}
                        transition={{ duration: 0.16 }}
                        className={cn(
                          "absolute right-0 bottom-0 h-3 w-3 rounded-full border-2 bg-emerald-500",
                          isDark ? "border-[#181820]" : "border-white"
                        )}
                      />
                    )}
                  </AnimatePresence>
                </motion.button>

                {/* Плавный морфинг правой части шапки между инфо собеседника и строкой поиска */}
                <div className="relative flex min-w-0 flex-1 items-center">
                  <AnimatePresence mode="popLayout" initial={false}>
                    {chatSearchOpen ? (
                      <motion.div
                        key="header-search-mode"
                        initial={{ opacity: 0 }}
                        animate={{ opacity: 1 }}
                        exit={{ opacity: 0 }}
                        transition={{ duration: 0.16 }}
                        className="flex min-w-0 flex-1 items-center gap-2.5"
                      >
                        <motion.div
                          style={{ originX: 1 }}
                          initial={{
                            opacity: 0,
                            scaleX: 0.42,
                            filter: "blur(5px)",
                          }}
                          animate={{
                            opacity: 1,
                            scaleX: 1,
                            filter: "blur(0px)",
                          }}
                          exit={{
                            opacity: 0,
                            scaleX: 0.52,
                            filter: "blur(4px)",
                          }}
                          transition={{
                            type: "spring",
                            stiffness: 420,
                            damping: 30,
                            mass: 0.62,
                          }}
                          className={cn(
                            "flex h-10 min-w-0 flex-1 items-center gap-2 rounded-full border px-3.5 transition-colors",
                            isDark
                              ? "border-zinc-800/80 bg-[#23232d] focus-within:border-zinc-700"
                              : "border-zinc-200 bg-zinc-100 focus-within:border-zinc-300 focus-within:bg-white"
                          )}
                        >
                          <Search className="h-[18px] w-[18px] shrink-0 text-zinc-400" />

                          <AnimatePresence initial={false}>
                            {appliedDateRange && (
                              <motion.span
                                key="applied-date-chip"
                                initial={{ opacity: 0, scale: 0.72, x: -6 }}
                                animate={{ opacity: 1, scale: 1, x: 0 }}
                                exit={{ opacity: 0, scale: 0.72, x: -6 }}
                                transition={{
                                  type: "spring",
                                  stiffness: 460,
                                  damping: 28,
                                }}
                                className="inline-flex shrink-0 items-center gap-1 rounded-full bg-sky-500/20 px-2.5 py-0.5 text-[12px] font-medium text-sky-400"
                              >
                                {appliedDateRange.label}
                                <button
                                  type="button"
                                  onClick={() => {
                                    setAppliedDateRange(null);
                                    setSearchDropdownOpen(true);
                                  }}
                                  className="hover:text-sky-200 cursor-pointer"
                                >
                                  <X className="h-3 w-3" />
                                </button>
                              </motion.span>
                            )}
                          </AnimatePresence>

                          <input
                            ref={chatSearchInputRef}
                            type="text"
                            value={chatSearchQuery}
                            onFocus={() => setSearchDropdownOpen(true)}
                            onChange={(e) => {
                              setChatSearchQuery(e.target.value);
                              setSearchDropdownOpen(true);
                            }}
                            onKeyDown={(e) => {
                              if (
                                e.key === "Enter" &&
                                chatSearchResults.length > 0
                              ) {
                                e.preventDefault();
                                stepSearchMatch(e.shiftKey ? "newer" : "older");
                              }
                            }}
                            placeholder="Поиск"
                            aria-label="Поиск по сообщениям"
                            className={cn(
                              "h-full min-w-0 flex-1 bg-transparent text-[14.5px] outline-none",
                              isDark
                                ? "text-zinc-100 placeholder:text-zinc-500"
                                : "text-zinc-900 placeholder:text-zinc-400"
                            )}
                          />

                          <AnimatePresence initial={false}>
                            {(chatSearchQuery || appliedDateRange) && (
                              <motion.div
                                key="search-match-nav"
                                initial={{ opacity: 0, scale: 0.82, x: 6 }}
                                animate={{ opacity: 1, scale: 1, x: 0 }}
                                exit={{ opacity: 0, scale: 0.82, x: 6 }}
                                transition={{
                                  type: "spring",
                                  stiffness: 440,
                                  damping: 28,
                                }}
                                className="flex shrink-0 items-center gap-0.5"
                              >
                                <motion.button
                                  type="button"
                                  whileTap={{ scale: 0.86 }}
                                  onClick={() => stepSearchMatch("older")}
                                  disabled={chatSearchResults.length === 0}
                                  aria-label="Предыдущее совпадение"
                                  className="flex h-7 w-7 items-center justify-center rounded-full text-zinc-400 transition-colors hover:bg-white/[0.08] hover:text-zinc-100 disabled:opacity-35 cursor-pointer"
                                >
                                  <ChevronUp className="h-4 w-4" />
                                </motion.button>
                                <motion.button
                                  type="button"
                                  whileTap={{ scale: 0.86 }}
                                  onClick={() => stepSearchMatch("newer")}
                                  disabled={chatSearchResults.length === 0}
                                  aria-label="Следующее совпадение"
                                  className="flex h-7 w-7 items-center justify-center rounded-full text-zinc-400 transition-colors hover:bg-white/[0.08] hover:text-zinc-100 disabled:opacity-35 cursor-pointer"
                                >
                                  <ChevronDown className="h-4 w-4" />
                                </motion.button>
                              </motion.div>
                            )}
                          </AnimatePresence>

                          <motion.button
                            type="button"
                            whileHover={{ scale: 1.08 }}
                            whileTap={{ scale: 0.88 }}
                            onClick={() => {
                              if (chatSearchQuery || appliedDateRange) {
                                setChatSearchQuery("");
                                setAppliedDateRange(null);
                                setChatSearchResults([]);
                                setSearchDropdownOpen(true);
                                chatSearchInputRef.current?.focus();
                              } else {
                                handleCloseChatSearch();
                              }
                            }}
                            aria-label="Очистить или закрыть поиск"
                            className="flex h-7 w-7 shrink-0 items-center justify-center rounded-full text-zinc-400 transition-colors hover:bg-white/[0.08] hover:text-zinc-100 cursor-pointer"
                          >
                            <X className="h-4 w-4" />
                          </motion.button>
                        </motion.div>

                        <motion.button
                          type="button"
                          initial={{ opacity: 0, scale: 0.5, rotate: -16 }}
                          animate={{ opacity: 1, scale: 1, rotate: 0 }}
                          exit={{ opacity: 0, scale: 0.5, rotate: 14 }}
                          whileHover={{ scale: 1.08 }}
                          whileTap={{ scale: 0.9 }}
                          transition={{
                            type: "spring",
                            stiffness: 450,
                            damping: 26,
                            mass: 0.55,
                          }}
                          onClick={() => setCalendarOpen((v) => !v)}
                          aria-label="Поиск по дате или периоду"
                          className={cn(
                            "flex h-9 w-9 shrink-0 items-center justify-center rounded-full transition-colors cursor-pointer",
                            calendarOpen || appliedDateRange
                              ? "bg-sky-500/20 text-sky-400"
                              : isDark
                                ? "text-zinc-300 hover:bg-white/[0.06] hover:text-white"
                                : "text-zinc-600 hover:bg-zinc-100 hover:text-zinc-900"
                          )}
                        >
                          <Calendar className="h-5 w-5" />
                        </motion.button>
                      </motion.div>
                    ) : (
                      <motion.div
                        key="header-normal-mode"
                        initial={{ opacity: 0, x: -8, filter: "blur(4px)" }}
                        animate={{ opacity: 1, x: 0, filter: "blur(0px)" }}
                        exit={{ opacity: 0, x: -8, filter: "blur(4px)" }}
                        transition={{
                          type: "spring",
                          stiffness: 430,
                          damping: 31,
                          mass: 0.6,
                        }}
                        className="flex min-w-0 flex-1 items-center justify-between gap-3"
                      >
                        <div className="flex min-w-0 flex-col pl-0.5">
                          <span className="truncate text-[16px] font-semibold leading-tight">
                            {activePeerObj.display_name}
                          </span>
                          <span className="truncate text-[13px] text-zinc-400">
                            {Boolean(peerRecordingVoice[activePeerObj.username]) && (
                              <span className="font-medium text-sky-400">
                                записывает голосовое...
                              </span>
                            )}
                            {!peerRecordingVoice[activePeerObj.username] &&
                              Boolean(peerTyping[activePeerObj.username]) && (
                                <span className="font-medium text-sky-400">
                                  печатает...
                                </span>
                              )}
                            {!peerRecordingVoice[activePeerObj.username] &&
                              !peerTyping[activePeerObj.username] &&
                              activePeerObj.is_online && (
                                <span className="font-medium text-emerald-400">
                                  в сети
                                </span>
                              )}
                            {!peerRecordingVoice[activePeerObj.username] &&
                              !peerTyping[activePeerObj.username] &&
                              !activePeerObj.is_online &&
                              "был(а) недавно"}
                          </span>
                        </div>

                        {/* Правый блок иконок шапки чата: Звонок, Поиск (лупа) и 3 вертикальные точки */}
                        <div className="flex shrink-0 items-center gap-1 pr-1">
                          <motion.button
                            type="button"
                            whileHover={{ scale: 1.08 }}
                            whileTap={{ scale: 0.9 }}
                            aria-label="Позвонить"
                            className={cn(
                              "flex h-9 w-9 items-center justify-center rounded-full transition-colors cursor-pointer",
                              isDark
                                ? "text-zinc-400 hover:bg-white/[0.06] hover:text-zinc-100"
                                : "text-zinc-500 hover:bg-zinc-100 hover:text-zinc-900"
                            )}
                          >
                            <Phone className="h-5 w-5" />
                          </motion.button>
                          <motion.button
                            type="button"
                            whileHover={{ scale: 1.08 }}
                            whileTap={{ scale: 0.9 }}
                            onClick={handleOpenChatSearch}
                            aria-label="Поиск в чате"
                            className={cn(
                              "flex h-9 w-9 items-center justify-center rounded-full transition-colors cursor-pointer",
                              isDark
                                ? "text-zinc-400 hover:bg-white/[0.06] hover:text-zinc-100"
                                : "text-zinc-500 hover:bg-zinc-100 hover:text-zinc-900"
                            )}
                          >
                            <Search className="h-5 w-5" />
                          </motion.button>
                          <motion.button
                            type="button"
                            whileHover={{ scale: 1.08 }}
                            whileTap={{ scale: 0.9 }}
                            aria-label="Меню чата"
                            className={cn(
                              "flex h-9 w-9 items-center justify-center rounded-full transition-colors cursor-pointer",
                              isDark
                                ? "text-zinc-400 hover:bg-white/[0.06] hover:text-zinc-100"
                                : "text-zinc-500 hover:bg-zinc-100 hover:text-zinc-900"
                            )}
                          >
                            <MoreVertical className="h-5 w-5" />
                          </motion.button>
                        </div>
                      </motion.div>
                    )}
                  </AnimatePresence>
                </div>
              </motion.div>

              {/* Выпадашка результатов поиска строго по ширине капсулы ввода (между аватаром и календарём, как в ТГ) */}
              <div className="pointer-events-none w-full max-w-[740px] pl-[66px] pr-[60px]">
                <AnimatePresence>
                  {chatSearchOpen &&
                    searchDropdownOpen &&
                    (chatSearchQuery.trim().length > 0 || appliedDateRange) && (
                      <motion.div
                        key="chat-search-dropdown"
                        style={{ originY: 0 }}
                        initial={{
                          opacity: 0,
                          y: -8,
                          scaleY: 0.9,
                          scaleX: 0.985,
                          filter: "blur(6px)",
                        }}
                        animate={{
                          opacity: 1,
                          y: 0,
                          scaleY: 1,
                          scaleX: 1,
                          filter: "blur(0px)",
                        }}
                        exit={{
                          opacity: 0,
                          y: -6,
                          scaleY: 0.92,
                          scaleX: 0.985,
                          filter: "blur(5px)",
                        }}
                        transition={{
                          type: "spring",
                          stiffness: 430,
                          damping: 29,
                          mass: 0.62,
                        }}
                        onScroll={handleSearchDropdownScroll}
                        className={cn(
                          "pointer-events-auto mt-1 max-h-[340px] w-full overflow-y-auto rounded-[16px] border p-1.5 shadow-2xl backdrop-blur-2xl",
                          isDark
                            ? "border-zinc-800/90 bg-[#181820]/96 text-zinc-100"
                            : "border-zinc-200/90 bg-white/96 text-zinc-900"
                        )}
                      >
                      {chatSearchResults.length === 0 ? (
                        <motion.div
                          initial={{ opacity: 0 }}
                          animate={{ opacity: 1 }}
                          className="py-6 text-center text-[13.5px] text-zinc-400"
                        >
                          {chatSearchLoading
                            ? "Поиск по истории..."
                            : "Совпадений не найдено"}
                        </motion.div>
                      ) : (
                        <div className="space-y-0.5">
                          {chatSearchResults.map((item, idx) => {
                            const senderLabel = resolveSenderDisplayName(
                              item.sender_username
                            );
                            const isActiveMatch = idx === activeSearchMatchIdx;
                            return (
                              <motion.button
                                key={`sr-${item.message_id_short}-${item.ratchet_step}-${idx}`}
                                type="button"
                                initial={{ opacity: 0, y: 4 }}
                                animate={{ opacity: 1, y: 0 }}
                                transition={{
                                  duration: 0.15,
                                  delay: Math.min(idx, 7) * 0.016,
                                }}
                                onClick={() =>
                                  void jumpToSearchResult(item, idx, true)
                                }
                                className={cn(
                                  "relative flex w-full items-center gap-3 rounded-[14px] px-3 py-2 text-left transition-colors cursor-pointer",
                                  getSearchRowHoverClasses(isActiveMatch, isDark)
                                )}
                              >
                                {isActiveMatch && (
                                  <motion.span
                                    layoutId="search-dropdown-active-row"
                                    transition={{
                                      type: "spring",
                                      stiffness: 460,
                                      damping: 32,
                                    }}
                                    className={cn(
                                      "pointer-events-none absolute inset-0 rounded-[14px]",
                                      isDark ? "bg-white/[0.09]" : "bg-sky-50"
                                    )}
                                  />
                                )}
                                <div
                                  className={cn(
                                    "relative z-10 flex h-10 w-10 shrink-0 items-center justify-center rounded-full bg-gradient-to-br text-sm font-bold text-white shadow-xs",
                                    avatarGradientFor(item.sender_username)
                                  )}
                                >
                                  {initials(senderLabel)}
                                </div>
                                <div className="relative z-10 min-w-0 flex-1">
                                  <div className="flex items-center justify-between gap-2">
                                    <span className="truncate text-[14.5px] font-semibold">
                                      {senderLabel}
                                    </span>
                                    <span className="shrink-0 text-[12px] text-zinc-400">
                                      {formatSearchResultDate(item.timestamp_ms)}
                                    </span>
                                  </div>
                                  <p
                                    className={cn(
                                      "mt-0.5 truncate text-[13.5px]",
                                      isDark ? "text-zinc-300" : "text-zinc-600"
                                    )}
                                  >
                                    {item.reply_to_text ? (
                                      <span className="mr-1 text-zinc-400">
                                        ↪
                                      </span>
                                    ) : null}
                                    {renderHighlightedSnippet(
                                      item.decrypted_text,
                                      chatSearchQuery
                                    )}
                                  </p>
                                </div>
                              </motion.button>
                            );
                          })}
                          {chatSearchLoadingMore && (
                            <div className="py-2 text-center text-[12px] text-zinc-400">
                              Подгрузка следующих сообщений...
                            </div>
                          )}
                        </div>
                      )}
                    </motion.div>
                  )}
                </AnimatePresence>
              </div>
            </header>

            {/* Полновысотная область скролла: сообщения затухают ТОЛЬКО в 12px-зазоре над самой шапкой (0..20px), оставаясь видимыми в полупрозрачном виде, как на скрине ТГ Web */}
            <div
              ref={messagesContainerRef}
              onScroll={handleMessagesScroll}
              style={{
                maskImage:
                  "linear-gradient(to bottom, rgba(0,0,0,0.12) 0px, rgba(0,0,0,0.48) 12px, black 24px, black calc(100% - 24px), rgba(0,0,0,0.48) calc(100% - 12px), rgba(0,0,0,0.12) 100%)",
                WebkitMaskImage:
                  "linear-gradient(to bottom, rgba(0,0,0,0.12) 0px, rgba(0,0,0,0.48) 12px, black 24px, black calc(100% - 24px), rgba(0,0,0,0.48) calc(100% - 12px), rgba(0,0,0,0.12) 100%)",
              }}
              className={cn(
                "relative z-10 h-full w-full px-4",
                messages.length === 0 ? "overflow-hidden" : "overflow-y-auto"
              )}
            >
              <div
                className={cn(
                  "mx-auto flex min-h-full w-full max-w-[740px] flex-col justify-end transition-[padding] duration-300",
                  activePlayingVoiceMessage ? "pt-[140px]" : "pt-[84px]"
                )}
              >
              {messages.map((m, idx) => {
                const isMine = m.sender_username === activeUsername;
                const prevMsg = idx > 0 ? messages[idx - 1] : undefined;
                const nextMsg =
                  idx + 1 < messages.length ? messages[idx + 1] : undefined;

                const showDateSeparator =
                  !prevMsg ||
                  !isSameCalendarDay(prevMsg.timestamp_ms, m.timestamp_ms);
                const isFirstInGroup =
                  showDateSeparator || !isGroupedWithAdjacent(prevMsg, m);
                const isLastInGroup = !isGroupedWithAdjacent(m, nextMsg);
                const bubbleShape = getBubbleShapeClasses(
                  isMine,
                  isFirstInGroup,
                  isLastInGroup
                );

                return (
                  <React.Fragment key={`${m.message_id_short}-${m.ratchet_step}`}>
                    {showDateSeparator && (
                      <div className="my-3.5 flex items-center justify-center select-none">
                        <span
                          className={cn(
                            "rounded-full border px-3.5 py-1 text-[13px] font-medium shadow-sm backdrop-blur-md",
                            isDark
                              ? "border-zinc-800/80 bg-[#17171f]/80 text-zinc-300"
                              : "border-zinc-200/80 bg-white/85 text-zinc-600"
                          )}
                        >
                          {formatDateSeparatorLabel(m.timestamp_ms)}
                        </span>
                      </div>
                    )}

                    <motion.div
                      id={`msg-bubble-${m.message_id_short}-${m.ratchet_step}`}
                      data-msg-short={m.message_id_short}
                      initial={{ opacity: 0, y: 6, scale: 0.985 }}
                      animate={
                        highlightedMessageId ===
                          `${m.message_id_short}-${m.ratchet_step}` ||
                        highlightedMessageId === m.message_id_short
                          ? { opacity: 1, y: 0, scale: [1, 1.022, 1] }
                          : { opacity: 1, y: 0, scale: 1 }
                      }
                      transition={{ duration: 0.28, ease: [0.22, 1, 0.36, 1] }}
                      onContextMenu={(e) => handleMessageContextMenu(e, m)}
                      onDoubleClick={() => handleStartReply(m)}
                      className={cn(
                        "flex flex-col",
                        isMine ? "items-end" : "items-start",
                        isFirstInGroup ? "mt-2.5" : "mt-[3px]"
                      )}
                    >
                      <div
                        className={cn(
                          "relative max-w-[540px] px-4 py-2 shadow-md backdrop-blur-md transition-all duration-300",
                          bubbleShape,
                          isMine
                            ? "bg-[#2b5278] text-white"
                            : isDark
                              ? "border border-zinc-800/80 bg-[#181820]/95 text-zinc-100"
                              : "border border-zinc-200/90 bg-white/95 text-zinc-900",
                          (highlightedMessageId ===
                            `${m.message_id_short}-${m.ratchet_step}` ||
                            highlightedMessageId === m.message_id_short) &&
                            "ring-2 ring-sky-400 shadow-lg shadow-sky-500/35"
                        )}
                      >
                        {/* Встроенный блок цитируемого сообщения (Reply Quote), клик скроллит к оригиналу */}
                        {m.reply_to_text && (
                          <button
                            type="button"
                            onClick={(ev) => {
                              ev.stopPropagation();
                              scrollToQuotedMessage(m.reply_to_message_id_short);
                            }}
                            className={cn(
                              "mb-1.5 flex w-full flex-col rounded-r-lg border-l-2 py-1 pr-2.5 pl-2.5 text-left transition-colors cursor-pointer",
                              getReplyQuoteClasses(isMine, isDark)
                            )}
                          >
                            <span
                              className={cn(
                                "truncate text-[13px] font-semibold leading-tight",
                                isMine ? "text-sky-200" : "text-sky-400"
                              )}
                            >
                              {resolveSenderDisplayName(m.reply_to_sender)}
                            </span>
                            <span
                              className={cn(
                                "truncate text-[13.5px] leading-snug",
                                isMine ? "text-sky-100/85" : "text-zinc-400"
                              )}
                            >
                              {m.reply_to_text}
                            </span>
                          </button>
                        )}

                        {/* Аккуратная короткая микро-капелька (~2px) по диагонали вниз и вправо (↘) */}
                        {isLastInGroup && isMine && (
                          <svg
                            viewBox="0 0 12 12"
                            width="12"
                            height="12"
                            aria-hidden="true"
                            className="pointer-events-none absolute -right-[2px] -bottom-[2px] text-[#2b5278]"
                          >
                            <path
                              d="M 2 9.5 L 10 2 C 10 5.6 10.5 8.1 11.4 9.9 C 11.8 10.7 11.0 11.5 10.1 11.2 C 7.9 10.4 5.2 9.5 2 9.5 Z"
                              fill="currentColor"
                            />
                          </svg>
                        )}
                        {isLastInGroup && !isMine && (
                          <svg
                            viewBox="0 0 12 12"
                            width="12"
                            height="12"
                            aria-hidden="true"
                            style={{ transform: "scaleX(-1)" }}
                            className={cn(
                              "pointer-events-none absolute -bottom-[2px] -left-[2px]",
                              isDark ? "text-[#181820]" : "text-white"
                            )}
                          >
                            <path
                              d="M 2 9.5 L 10 2 C 10 5.6 10.5 8.1 11.4 9.9 C 11.8 10.7 11.0 11.5 10.1 11.2 C 7.9 10.4 5.2 9.5 2 9.5 Z"
                              fill="currentColor"
                            />
                          </svg>
                        )}

                        {m.voice_media_id ? (
                          <div className="flex items-end gap-2.5">
                            <VoiceMessageBubblePlayer
                              durationMs={m.voice_duration_ms ?? 0}
                              waveform={m.voice_waveform}
                              isMine={isMine}
                              isDark={isDark}
                              isPlaying={
                                playingVoiceMediaId === m.voice_media_id &&
                                isVoiceAudioPlaying
                              }
                              isLoadingChunks={
                                loadingVoiceMediaId === m.voice_media_id
                              }
                              downloadProgress={
                                loadingVoiceMediaId === m.voice_media_id
                                  ? loadingVoiceProgress
                                  : 0
                              }
                              playbackProgress={
                                playingVoiceMediaId === m.voice_media_id
                                  ? voicePlaybackProgress
                                  : 0
                              }
                              currentTimeMs={
                                playingVoiceMediaId === m.voice_media_id
                                  ? voicePlaybackTimeMs
                                  : 0
                              }
                              isUnlistened={
                                !isMine && !listenedVoiceIds[m.voice_media_id]
                              }
                              onTogglePlay={() =>
                                void playVoiceMessageInternal(m)
                              }
                              onSeekRatio={(ratio) =>
                                handleSeekVoiceMessage(m, ratio)
                              }
                            />

                            <span
                              className={cn(
                                "mb-0.5 inline-flex shrink-0 select-none items-center gap-1 text-[11.5px] leading-none",
                                isMine ? "text-sky-100/75" : "text-zinc-400"
                              )}
                            >
                              <span>{formatShortTime(m.timestamp_ms)}</span>
                              {isMine &&
                                (m.is_read_by_peer ? (
                                  <span title="Прочитано" className="inline-flex">
                                    <CheckCheck className="h-4 w-4 text-sky-300" />
                                  </span>
                                ) : (
                                  <span title="Отправлено" className="inline-flex">
                                    <Check className="h-4 w-4 opacity-75" />
                                  </span>
                                ))}
                            </span>
                          </div>
                        ) : (
                          <div className="text-[15.5px] leading-[1.35] whitespace-pre-wrap break-words">
                            <span>{m.decrypted_text}</span>
                            <span
                              className={cn(
                                "float-right ml-2.5 mt-2 inline-flex translate-y-[2px] select-none items-center gap-1 text-[11.5px] leading-none",
                                isMine ? "text-sky-100/75" : "text-zinc-400"
                              )}
                            >
                              {m.is_edited && (
                                <span className="italic opacity-80">изм.</span>
                              )}
                              <span>{formatShortTime(m.timestamp_ms)}</span>

                              {isMine &&
                                (m.is_read_by_peer ? (
                                  <span title="Прочитано" className="inline-flex">
                                    <CheckCheck className="h-4 w-4 text-sky-300" />
                                  </span>
                                ) : (
                                  <span title="Отправлено" className="inline-flex">
                                    <Check className="h-4 w-4 opacity-75" />
                                  </span>
                                ))}
                            </span>
                          </div>
                        )}
                      </div>
                    </motion.div>
                  </React.Fragment>
                );
              })}
              <div
                ref={messagesEndRef}
                className={cn(
                  "w-full shrink-0",
                  replyingToMessage || editingMessage ? "h-[134px]" : "h-[76px]"
                )}
              />
              </div>
            </div>

            {/* Плавающая кнопка быстрого скролла вниз «↓» у правого края центральной колонки чата */}
            <AnimatePresence>
              {showScrollToBottom && messages.length > 0 && (
                <motion.button
                  key="scroll-to-bottom-btn"
                  type="button"
                  onClick={() => scrollToBottom("smooth")}
                  aria-label="Прокрутить вниз"
                  initial={{ opacity: 0, scale: 0.7, y: 12 }}
                  animate={{ opacity: 1, scale: 1, y: 0 }}
                  exit={{ opacity: 0, scale: 0.7, y: 12 }}
                  transition={{
                    type: "spring",
                    stiffness: 420,
                    damping: 26,
                  }}
                  whileTap={{ scale: 0.92 }}
                  className={cn(
                    "absolute bottom-[78px] left-1/2 z-20 ml-[322px] flex h-11 w-11 items-center justify-center rounded-full border shadow-xl backdrop-blur-xl transition-colors cursor-pointer",
                    isDark
                      ? "border-zinc-800/90 bg-[#17171f]/90 text-zinc-200 hover:bg-zinc-800/90"
                      : "border-zinc-200/90 bg-white/95 text-zinc-700 hover:bg-zinc-100"
                  )}
                >
                  <ChevronDown className="h-6 w-6" />
                  {unseenBelowCount > 0 && (
                    <span className="absolute -top-1.5 -right-1 flex h-5 min-w-5 items-center justify-center rounded-full bg-sky-500 px-1.5 text-[10px] font-bold text-white shadow-sm">
                      {unseenBelowCount}
                    </span>
                  )}
                </motion.button>
              )}
            </AnimatePresence>

            {/* Всплывающее уведомление «Скопировано» */}
            <AnimatePresence>
              {copiedToastVisible && (
                <motion.div
                  key="copied-toast"
                  initial={{ opacity: 0, y: -10, scale: 0.92 }}
                  animate={{ opacity: 1, y: 0, scale: 1 }}
                  exit={{ opacity: 0, y: -10, scale: 0.92 }}
                  transition={{ duration: 0.16 }}
                  className={cn(
                    "pointer-events-none absolute top-20 left-1/2 z-30 -translate-x-1/2 rounded-full border px-4 py-1.5 text-xs font-medium shadow-xl backdrop-blur-xl",
                    isDark
                      ? "border-zinc-700/80 bg-[#1c1c26]/95 text-zinc-100"
                      : "border-zinc-200 bg-white/95 text-zinc-800"
                  )}
                >
                  Текст скопирован в буфер обмена
                </motion.div>
              )}
            </AnimatePresence>

            {/* Контекстное меню ПКМ по сообщению (в точном монохромном стиле Telegram Desktop на ПК) */}
            <AnimatePresence>
              {contextMenu && (
                <motion.div
                  key="msg-context-menu"
                  initial={{ opacity: 0, scale: 0.92, y: 4 }}
                  animate={{ opacity: 1, scale: 1, y: 0 }}
                  exit={{ opacity: 0, scale: 0.94, y: 4 }}
                  transition={{
                    type: "spring",
                    stiffness: 460,
                    damping: 28,
                    mass: 0.55,
                  }}
                  style={{
                    left: contextMenu.x,
                    top: contextMenu.y,
                  }}
                  onClick={(ev) => ev.stopPropagation()}
                  className={cn(
                    "fixed z-50 w-[208px] overflow-hidden rounded-[14px] border p-1 shadow-2xl backdrop-blur-2xl",
                    isDark
                      ? "border-zinc-800/85 bg-[#1c1c24]/95 text-zinc-100"
                      : "border-zinc-200/90 bg-white/95 text-zinc-800"
                  )}
                >
                  <button
                    type="button"
                    onClick={() => handleStartReply(contextMenu.message)}
                    className={cn(
                      "flex w-full items-center gap-3.5 rounded-[10px] px-3 py-[7px] text-left text-[14px] font-medium transition-colors cursor-pointer",
                      isDark ? "hover:bg-white/[0.08]" : "hover:bg-zinc-100"
                    )}
                  >
                    <Reply
                      className={cn(
                        "h-[18px] w-[18px] shrink-0 stroke-[1.8]",
                        isDark ? "text-zinc-200" : "text-zinc-700"
                      )}
                    />
                    <span>Ответить</span>
                  </button>

                  {contextMenu.message.sender_username === activeUsername &&
                    !contextMenu.message.voice_media_id &&
                    !contextMenu.message.message_id_short.startsWith("opt-") && (
                      <button
                        type="button"
                        onClick={() => handleStartEdit(contextMenu.message)}
                        className={cn(
                          "flex w-full items-center gap-3.5 rounded-[10px] px-3 py-[7px] text-left text-[14px] font-medium transition-colors cursor-pointer",
                          isDark ? "hover:bg-white/[0.08]" : "hover:bg-zinc-100"
                        )}
                      >
                        <Pencil
                          className={cn(
                            "h-[18px] w-[18px] shrink-0 stroke-[1.8]",
                            isDark ? "text-zinc-200" : "text-zinc-700"
                          )}
                        />
                        <span>Изменить</span>
                      </button>
                    )}

                  {!contextMenu.message.voice_media_id && (
                    <button
                      type="button"
                      onClick={() => handleCopyMessageText(contextMenu.message)}
                      className={cn(
                        "flex w-full items-center gap-3.5 rounded-[10px] px-3 py-[7px] text-left text-[14px] font-medium transition-colors cursor-pointer",
                        isDark ? "hover:bg-white/[0.08]" : "hover:bg-zinc-100"
                      )}
                    >
                      <Copy
                        className={cn(
                          "h-[18px] w-[18px] shrink-0 stroke-[1.8]",
                          isDark ? "text-zinc-200" : "text-zinc-700"
                        )}
                      />
                      <span>Копировать текст</span>
                    </button>
                  )}

                  <button
                    type="button"
                    onClick={() => handleOpenDeleteModal(contextMenu.message)}
                    className={cn(
                      "flex w-full items-center gap-3.5 rounded-[10px] px-3 py-[7px] text-left text-[14px] font-medium transition-colors cursor-pointer",
                      isDark
                        ? "text-rose-400 hover:bg-rose-500/12"
                        : "text-rose-600 hover:bg-rose-50"
                    )}
                  >
                    <Trash2 className="h-[18px] w-[18px] shrink-0 stroke-[1.8]" />
                    <span>Удалить</span>
                  </button>
                </motion.div>
              )}
            </AnimatePresence>

            {/* Модальное окно подтверждения удаления сообщения как в Telegram (с галочкой «Также удалить для ...») */}
            <AnimatePresence>
              {deleteModalMessage && (
                <motion.div
                  key="delete-confirm-backdrop"
                  initial={{ opacity: 0 }}
                  animate={{ opacity: 1 }}
                  exit={{ opacity: 0 }}
                  transition={{ duration: 0.15 }}
                  onClick={() => setDeleteModalMessage(null)}
                  className="fixed inset-0 z-50 flex items-center justify-center bg-black/55 px-4 backdrop-blur-xs"
                >
                  <motion.div
                    initial={{ opacity: 0, scale: 0.92, y: 8 }}
                    animate={{ opacity: 1, scale: 1, y: 0 }}
                    exit={{ opacity: 0, scale: 0.94, y: 8 }}
                    transition={{
                      type: "spring",
                      stiffness: 440,
                      damping: 30,
                      mass: 0.6,
                    }}
                    onClick={(ev) => ev.stopPropagation()}
                    className={cn(
                      "w-full max-w-[340px] rounded-2xl border p-5 shadow-2xl",
                      isDark
                        ? "border-zinc-800/90 bg-[#17212b] text-zinc-100"
                        : "border-zinc-200 bg-white text-zinc-900"
                    )}
                  >
                    <h3 className="text-[16px] font-semibold">
                      Удалить сообщение
                    </h3>
                    <p
                      className={cn(
                        "mt-2 text-[13.5px] leading-relaxed",
                        isDark ? "text-zinc-300" : "text-zinc-600"
                      )}
                    >
                      Вы точно хотите удалить это сообщение?
                    </p>

                    <label className="mt-4 flex items-center gap-3 select-none cursor-pointer">
                      <input
                        type="checkbox"
                        checked={deleteForEveryone}
                        onChange={(e) =>
                          setDeleteForEveryone(e.target.checked)
                        }
                        className="h-4 w-4 rounded border-zinc-600 accent-sky-500 cursor-pointer"
                      />
                      <span
                        className={cn(
                          "text-[13.5px]",
                          isDark ? "text-zinc-200" : "text-zinc-800"
                        )}
                      >
                        Также удалить для {activePeerObj.display_name}
                      </span>
                    </label>

                    <div className="mt-5 flex items-center justify-end gap-2">
                      <button
                        type="button"
                        onClick={() => setDeleteModalMessage(null)}
                        className={cn(
                          "rounded-xl px-4 py-2 text-[13.5px] font-medium transition-colors cursor-pointer",
                          isDark
                            ? "text-sky-400 hover:bg-sky-500/10"
                            : "text-sky-600 hover:bg-sky-50"
                        )}
                      >
                        Отмена
                      </button>
                      <button
                        type="button"
                        onClick={() => void handleConfirmDeleteMessage()}
                        className={cn(
                          "rounded-xl px-4 py-2 text-[13.5px] font-medium text-rose-400 transition-colors cursor-pointer",
                          isDark
                            ? "hover:bg-rose-500/15"
                            : "text-rose-600 hover:bg-rose-50"
                        )}
                      >
                        Удалить
                      </button>
                    </div>
                  </motion.div>
                </motion.div>
              )}
            </AnimatePresence>

            {/* Модальное окно календаря (переход к дню или выбор периода для поиска) */}
            <AnimatePresence>
              {calendarOpen && (
                <motion.div
                  key="calendar-modal-backdrop"
                  initial={{ opacity: 0 }}
                  animate={{ opacity: 1 }}
                  exit={{ opacity: 0 }}
                  transition={{ duration: 0.16 }}
                  onClick={() => setCalendarOpen(false)}
                  className="fixed inset-0 z-50 flex items-center justify-center bg-black/55 px-4 backdrop-blur-xs"
                >
                  <motion.div
                    initial={{ opacity: 0, scale: 0.92, y: 10 }}
                    animate={{ opacity: 1, scale: 1, y: 0 }}
                    exit={{ opacity: 0, scale: 0.94, y: 10 }}
                    transition={{
                      type: "spring",
                      stiffness: 440,
                      damping: 30,
                      mass: 0.6,
                    }}
                    onClick={(ev) => ev.stopPropagation()}
                    className={cn(
                      "w-full max-w-[340px] overflow-hidden rounded-[22px] border p-4 shadow-2xl",
                      isDark
                        ? "border-zinc-800/90 bg-[#1e1e26] text-zinc-100"
                        : "border-zinc-200 bg-white text-zinc-900"
                    )}
                  >
                    <div className="flex items-center justify-between">
                      <div className="flex items-center gap-2.5 overflow-hidden">
                        <motion.button
                          type="button"
                          whileHover={{ scale: 1.08 }}
                          whileTap={{ scale: 0.88 }}
                          onClick={() => setCalendarOpen(false)}
                          aria-label="Закрыть календарь"
                          className="flex h-8 w-8 shrink-0 items-center justify-center rounded-full text-zinc-400 transition-colors hover:bg-white/[0.08] hover:text-zinc-100 cursor-pointer"
                        >
                          <X className="h-4 w-4" />
                        </motion.button>
                        <AnimatePresence mode="popLayout" initial={false}>
                          <motion.span
                            key={`cal-title-${calendarViewDate.getFullYear()}-${calendarViewDate.getMonth()}`}
                            initial={{
                              opacity: 0,
                              y: calendarSlideDir * 10,
                            }}
                            animate={{ opacity: 1, y: 0 }}
                            exit={{
                              opacity: 0,
                              y: calendarSlideDir * -10,
                            }}
                            transition={{
                              type: "spring",
                              stiffness: 460,
                              damping: 32,
                            }}
                            className="text-[16px] font-semibold"
                          >
                            {MONTH_NAMES_RU[calendarViewDate.getMonth()]}{" "}
                            {calendarViewDate.getFullYear()}
                          </motion.span>
                        </AnimatePresence>
                      </div>

                      <div className="flex items-center gap-1">
                        <motion.button
                          type="button"
                          whileHover={{ scale: 1.08 }}
                          whileTap={{ scale: 0.86 }}
                          aria-label="Предыдущий месяц"
                          onClick={() => {
                            setCalendarSlideDir(-1);
                            setCalendarViewDate(
                              (d) =>
                                new Date(d.getFullYear(), d.getMonth() - 1, 1)
                            );
                          }}
                          className="flex h-8 w-8 items-center justify-center rounded-full text-sky-400 transition-colors hover:bg-white/[0.08] cursor-pointer"
                        >
                          <ChevronUp className="h-4 w-4" />
                        </motion.button>
                        <motion.button
                          type="button"
                          whileHover={{ scale: 1.08 }}
                          whileTap={{ scale: 0.86 }}
                          aria-label="Следующий месяц"
                          onClick={() => {
                            setCalendarSlideDir(1);
                            setCalendarViewDate(
                              (d) =>
                                new Date(d.getFullYear(), d.getMonth() + 1, 1)
                            );
                          }}
                          className="flex h-8 w-8 items-center justify-center rounded-full text-sky-400 transition-colors hover:bg-white/[0.08] cursor-pointer"
                        >
                          <ChevronDown className="h-4 w-4" />
                        </motion.button>
                      </div>
                    </div>

                    {/* Переключатель режима: конкретный День или Период с плавной пружинной плашкой */}
                    <div
                      className={cn(
                        "mt-3 grid grid-cols-2 rounded-xl p-1 text-[12.5px] font-medium",
                        isDark ? "bg-zinc-900/80" : "bg-zinc-100"
                      )}
                    >
                      <button
                        type="button"
                        onClick={() => {
                          setCalendarMode("day");
                          setCalEndDate(null);
                        }}
                        className={cn(
                          "relative rounded-lg py-1.5 transition-colors cursor-pointer",
                          calendarMode === "day"
                            ? "text-white"
                            : "text-zinc-400 hover:text-zinc-200"
                        )}
                      >
                        {calendarMode === "day" && (
                          <motion.span
                            layoutId="calendar-mode-active-pill"
                            transition={{
                              type: "spring",
                              stiffness: 480,
                              damping: 32,
                            }}
                            className="pointer-events-none absolute inset-0 rounded-lg bg-sky-500 shadow-xs"
                          />
                        )}
                        <span className="relative z-10">День</span>
                      </button>
                      <button
                        type="button"
                        onClick={() => setCalendarMode("period")}
                        className={cn(
                          "relative rounded-lg py-1.5 transition-colors cursor-pointer",
                          calendarMode === "period"
                            ? "text-white"
                            : "text-zinc-400 hover:text-zinc-200"
                        )}
                      >
                        {calendarMode === "period" && (
                          <motion.span
                            layoutId="calendar-mode-active-pill"
                            transition={{
                              type: "spring",
                              stiffness: 480,
                              damping: 32,
                            }}
                            className="pointer-events-none absolute inset-0 rounded-lg bg-sky-500 shadow-xs"
                          />
                        )}
                        <span className="relative z-10">Период</span>
                      </button>
                    </div>

                    {/* Дни недели */}
                    <div className="mt-3 grid grid-cols-7 text-center text-[12px] font-medium">
                      {["Пн", "Вт", "Ср", "Чт", "Пт", "Сб", "Вс"].map(
                        (wd, idx) => (
                          <div
                            key={wd}
                            className={cn(
                              "py-1",
                              idx >= 5 ? "text-rose-400" : "text-zinc-400"
                            )}
                          >
                            {wd}
                          </div>
                        )
                      )}
                    </div>

                    {/* Сетка чисел месяца с вертикальным слайдом при перелистывании */}
                    <div className="mt-1 overflow-hidden">
                      <AnimatePresence mode="popLayout" initial={false}>
                        <motion.div
                          key={`cal-grid-${calendarViewDate.getFullYear()}-${calendarViewDate.getMonth()}`}
                          initial={{
                            opacity: 0,
                            y: calendarSlideDir * 16,
                          }}
                          animate={{ opacity: 1, y: 0 }}
                          exit={{
                            opacity: 0,
                            y: calendarSlideDir * -16,
                          }}
                          transition={{
                            type: "spring",
                            stiffness: 430,
                            damping: 32,
                            mass: 0.6,
                          }}
                          className="grid grid-cols-7 gap-y-1 text-center text-[13.5px]"
                        >
                          {buildCalendarDays(
                            calendarViewDate.getFullYear(),
                            calendarViewDate.getMonth()
                          ).map((day, idx) => {
                            if (!day) {
                              return <div key={`empty-${idx}`} />;
                            }
                            const dayMs = day.getTime();
                            const todayMs = Date.now();
                            const isFuture =
                              dayMs > todayMs &&
                              !isSameCalendarDay(dayMs, todayMs);
                            const isStart =
                              calStartDate !== null &&
                              isSameCalendarDay(dayMs, calStartDate.getTime());
                            const isEnd =
                              calEndDate !== null &&
                              isSameCalendarDay(dayMs, calEndDate.getTime());
                            const inRange =
                              calStartDate !== null &&
                              calEndDate !== null &&
                              dayMs > calStartDate.getTime() &&
                              dayMs < calEndDate.getTime();
                            const isWeekend =
                              day.getDay() === 0 || day.getDay() === 6;

                            return (
                              <motion.button
                                key={day.toISOString()}
                                type="button"
                                disabled={isFuture}
                                whileTap={
                                  isFuture ? undefined : { scale: 0.88 }
                                }
                                onClick={() => handleCalendarDayClick(day)}
                                className={cn(
                                  "mx-auto flex h-9 w-9 items-center justify-center rounded-full font-medium transition-colors cursor-pointer disabled:opacity-30 disabled:cursor-default",
                                  getCalendarDayCellClasses(
                                    isStart || isEnd,
                                    inRange,
                                    isWeekend,
                                    isDark
                                  )
                                )}
                              >
                                {day.getDate()}
                              </motion.button>
                            );
                          })}
                        </motion.div>
                      </AnimatePresence>
                    </div>

                    <motion.button
                      type="button"
                      disabled={!calStartDate}
                      whileHover={calStartDate ? { scale: 1.012 } : undefined}
                      whileTap={calStartDate ? { scale: 0.975 } : undefined}
                      onClick={() => void handleApplyCalendar()}
                      className="mt-4 w-full rounded-xl bg-sky-500 py-2.5 text-[14px] font-semibold text-white shadow-md transition-colors hover:bg-sky-400 disabled:opacity-45 cursor-pointer"
                    >
                      {calendarMode === "period"
                        ? "Показать за период"
                        : "Перейти к дате"}
                    </motion.button>
                  </motion.div>
                </motion.div>
              )}
            </AnimatePresence>

            {/* Плавающая нижняя капсула ввода (строго одной ширины 740px и на одном уровне bottom-3 с левым сайдбаром) */}
            <footer className="pointer-events-none absolute inset-x-0 bottom-3 z-20 px-4">
              <div className="mx-auto flex w-full max-w-[740px] flex-col items-center">
                <AnimatePresence>
                  {(replyingToMessage || editingMessage) && (
                    <motion.div
                      key="compose-action-banner"
                      initial={{ opacity: 0, y: 10, scale: 0.96 }}
                      animate={{ opacity: 1, y: 0, scale: 1 }}
                      exit={{ opacity: 0, y: 10, scale: 0.96 }}
                      transition={{
                        type: "spring",
                        stiffness: 420,
                        damping: 28,
                      }}
                      className={cn(
                        "pointer-events-auto mb-2 flex w-full items-center justify-between gap-3 rounded-2xl border px-4 py-2 shadow-lg backdrop-blur-xl",
                        isDark
                          ? "border-zinc-800/90 bg-[#17171f]/95 text-zinc-100"
                          : "border-zinc-200/90 bg-white/95 text-zinc-900"
                      )}
                    >
                      <div className="flex min-w-0 flex-1 items-center gap-2.5">
                        {editingMessage ? (
                          <Pencil className="h-4 w-4 shrink-0 text-amber-400" />
                        ) : (
                          <Reply className="h-4 w-4 shrink-0 text-sky-400" />
                        )}
                        <div
                          className={cn(
                            "h-7 w-0.5 shrink-0 rounded-full",
                            editingMessage ? "bg-amber-400" : "bg-sky-400"
                          )}
                        />
                        <div className="flex min-w-0 flex-1 flex-col">
                          <span
                            className={cn(
                              "truncate text-[11.5px] font-semibold leading-tight",
                              editingMessage ? "text-amber-400" : "text-sky-400"
                            )}
                          >
                            {editingMessage
                              ? "Редактирование сообщения"
                              : `В ответ ${resolveSenderDisplayName(replyingToMessage?.sender_username ?? "")}`}
                          </span>
                          <span className="truncate text-xs text-zinc-400">
                            {editingMessage?.decrypted_text ??
                              (replyingToMessage
                                ? formatMessageSummaryLabel(replyingToMessage)
                                : "")}
                          </span>
                        </div>
                      </div>

                      <button
                        type="button"
                        aria-label="Отменить действие"
                        onClick={() => {
                          if (editingMessage) {
                            setEditingMessage(null);
                            setMessageInput("");
                          } else {
                            setReplyingToMessage(null);
                          }
                        }}
                        className="rounded-full p-1 text-zinc-400 hover:bg-zinc-800/50 hover:text-zinc-200 cursor-pointer"
                      >
                        <X className="h-4 w-4" />
                      </button>
                    </motion.div>
                  )}
                </AnimatePresence>

                {/* Единая постоянная нижняя 52px капсула (НИКОГДА не размонтируется при старте/отмене ГС — бесшовный морфинг внутри!) */}
                <form
                  onSubmit={(ev) => {
                    if (voiceRecorderState !== "idle") {
                      ev.preventDefault();
                      void handleSendVoiceRecording();
                      return;
                    }
                    void handleSendMessage(ev);
                  }}
                  className="pointer-events-auto flex w-full items-center justify-center"
                >
                  <div
                    className={cn(
                      "relative flex h-[52px] w-full items-center gap-2 overflow-hidden rounded-full border shadow-xl backdrop-blur-xl transition-[padding] duration-200",
                      voiceRecorderState !== "idle"
                        ? "pr-1.5 pl-2"
                        : "pr-2 pl-5",
                      isDark
                        ? "border-zinc-800/90 bg-[#17171f]/94"
                        : "border-zinc-200/90 bg-white/95"
                    )}
                  >
                    <div className="relative flex h-full min-w-0 flex-1 items-center">
                      <AnimatePresence mode="popLayout" initial={false}>
                        {voiceRecorderState !== "idle" ? (
                          <VoiceRecorderControls
                            key="recorder-controls-slot"
                            isDark={isDark}
                            recorderState={voiceRecorderState}
                            elapsedMs={voiceElapsedMs}
                            samplesRef={voiceLiveSamplesRef}
                            previewBlobUrl={voicePreviewUrl}
                            onCancel={cancelVoiceRecording}
                            onPauseRecording={handlePauseVoiceRecording}
                            onResumeRecording={handleResumeVoiceRecording}
                          />
                        ) : (
                          <motion.input
                            key="text-input-slot"
                            ref={messageInputRef}
                            type="text"
                            value={messageInput}
                            onChange={(e) => handleInputTyping(e.target.value)}
                            placeholder="Сообщение"
                            aria-label="Сообщение"
                            initial={{ opacity: 0, x: -10, filter: "blur(4px)" }}
                            animate={{ opacity: 1, x: 0, filter: "blur(0px)" }}
                            exit={{ opacity: 0, x: -10, filter: "blur(4px)" }}
                            transition={{
                              type: "spring",
                              stiffness: 450,
                              damping: 32,
                              mass: 0.6,
                            }}
                            className={cn(
                              "h-full w-full min-w-0 bg-transparent text-[15.5px] outline-none",
                              isDark
                                ? "text-zinc-100 placeholder:text-zinc-500"
                                : "text-zinc-900 placeholder:text-zinc-400"
                            )}
                          />
                        )}
                      </AnimatePresence>
                    </div>

                    {/* Правый постоянный слот круглой кнопки: плавный морфинг Mic <-> Самолётик без пустых кадров */}
                    <div className="relative flex h-10 w-10 shrink-0 items-center justify-center">
                      <AnimatePresence mode="popLayout" initial={false}>
                        {voiceRecorderState !== "idle" ||
                        messageInput.trim().length > 0 ? (
                          <motion.button
                            key="origami-send-btn"
                            type="submit"
                            aria-label="Отправить сообщение"
                            initial={{
                              opacity: 0,
                              scale: 0.42,
                              rotate: -18,
                              filter: "blur(3px)",
                            }}
                            animate={{
                              opacity: 1,
                              scale: 1,
                              rotate: 0,
                              filter: "blur(0px)",
                            }}
                            exit={{
                              opacity: 0,
                              scale: 0.42,
                              rotate: 18,
                              filter: "blur(3px)",
                            }}
                            transition={{
                              type: "spring",
                              stiffness: 500,
                              damping: 28,
                              mass: 0.52,
                            }}
                            whileHover={{ scale: 1.05 }}
                            whileTap={{ scale: 0.89 }}
                            className="flex h-9.5 w-9.5 items-center justify-center overflow-hidden rounded-full bg-sky-500 text-white shadow-md transition-colors hover:bg-sky-400 cursor-pointer"
                          >
                            <OrigamiPaperPlaneIcon />
                          </motion.button>
                        ) : (
                          <motion.button
                            key="voice-mic-btn"
                            type="button"
                            onClick={() => void handleStartVoiceRecording()}
                            aria-label="Записать голосовое сообщение"
                            title="Записать голосовое сообщение"
                            initial={{
                              opacity: 0,
                              scale: 0.45,
                              rotate: 14,
                              filter: "blur(3px)",
                            }}
                            animate={{
                              opacity: 1,
                              scale: 1,
                              rotate: 0,
                              filter: "blur(0px)",
                            }}
                            exit={{
                              opacity: 0,
                              scale: 0.45,
                              rotate: -14,
                              filter: "blur(3px)",
                            }}
                            whileHover={{ scale: 1.07 }}
                            whileTap={{ scale: 0.89 }}
                            transition={{
                              type: "spring",
                              stiffness: 500,
                              damping: 28,
                              mass: 0.52,
                            }}
                            className={cn(
                              "flex h-9.5 w-9.5 items-center justify-center rounded-full transition-colors cursor-pointer",
                              isDark
                                ? "bg-zinc-800/80 text-zinc-400 hover:bg-zinc-700/80 hover:text-zinc-200"
                                : "bg-zinc-100 text-zinc-500 hover:bg-zinc-200 hover:text-zinc-800"
                            )}
                          >
                            <Mic className="h-[19px] w-[19px]" />
                          </motion.button>
                        )}
                      </AnimatePresence>
                    </div>
                  </div>
                </form>
            </div>
          </footer>
          </>
        )}
      </main>
    </div>
  );
};

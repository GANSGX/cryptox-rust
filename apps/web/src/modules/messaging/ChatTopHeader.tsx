import React from "react";
import { AnimatePresence, motion } from "framer-motion";
import {
  Calendar,
  ChevronDown,
  ChevronUp,
  MoreVertical,
  Phone,
  Search,
  X,
} from "lucide-react";
import {
  type ClientDecryptedMessageItem,
  type ClientDirectoryPeer,
} from "../../lib/protoWire";
import { cn } from "../../lib/utils";
import { ChatSearchDropdown } from "../search/ChatSearchDropdown";
import { TopVoiceMediaPlayerBar } from "../voice/TopVoiceMediaPlayerBar";
import {
  avatarGradientFor,
  getInitials,
  type AppliedDateRange,
} from "./chatFormatters";

export interface ChatTopHeaderProps {
  isDark: boolean;
  activePeerObj: ClientDirectoryPeer;
  isPeerTyping: boolean;
  isPeerRecordingVoice: boolean;
  chatSearchOpen: boolean;
  searchDropdownOpen: boolean;
  chatSearchQuery: string;
  appliedDateRange: AppliedDateRange | null;
  chatSearchResults: ClientDecryptedMessageItem[];
  chatSearchLoading: boolean;
  chatSearchLoadingMore: boolean;
  activeSearchMatchIdx: number;
  calendarOpen: boolean;
  chatSearchInputRef: React.RefObject<HTMLInputElement | null>;
  activePlayingVoiceMessage: ClientDecryptedMessageItem | null;
  voicePlaybackTimeMs: number;
  voicePlaybackProgress: number;
  isVoiceAudioPlaying: boolean;
  voicePlaybackRate: 1 | 1.5 | 2;
  voiceVolume: number;
  isVoiceMuted: boolean;
  hasPrevVoiceTrack: boolean;
  hasNextVoiceTrack: boolean;
  resolveSenderDisplayName: (uname: string) => string;
  onOpenChatSearch: () => void;
  onCloseChatSearch: () => void;
  onChangeSearchQuery: (q: string) => void;
  onFocusSearchInput: () => void;
  onClearAppliedDateRange: () => void;
  onClearSearchInputs: () => void;
  onStepSearchMatch: (dir: "older" | "newer") => void;
  onToggleCalendar: () => void;
  onSearchDropdownScroll: (e: React.UIEvent<HTMLDivElement>) => void;
  onSelectSearchResult: (item: ClientDecryptedMessageItem, idx: number) => void;
  onToggleVoicePlay: () => void;
  onPrevVoice: () => void;
  onNextVoice: () => void;
  onCycleVoiceRate: () => void;
  onToggleVoiceMute: () => void;
  onChangeVoiceVolume: (vol: number) => void;
  onJumpToPlayingVoice: () => void;
  onSeekPlayingVoice: (ratio: number) => void;
  onCloseVoicePlayer: () => void;
}

function getCalendarBtnClasses(
  isActive: boolean,
  isDark: boolean
): string {
  if (isActive) {
    return "bg-sky-500/20 text-sky-400";
  }
  if (isDark) {
    return "text-zinc-300 hover:bg-white/[0.06] hover:text-white";
  }
  return "text-zinc-600 hover:bg-zinc-100 hover:text-zinc-900";
}

export const ChatTopHeader: React.FC<ChatTopHeaderProps> = ({
  isDark,
  activePeerObj,
  isPeerTyping,
  isPeerRecordingVoice,
  chatSearchOpen,
  searchDropdownOpen,
  chatSearchQuery,
  appliedDateRange,
  chatSearchResults,
  chatSearchLoading,
  chatSearchLoadingMore,
  activeSearchMatchIdx,
  calendarOpen,
  chatSearchInputRef,
  activePlayingVoiceMessage,
  voicePlaybackTimeMs,
  voicePlaybackProgress,
  isVoiceAudioPlaying,
  voicePlaybackRate,
  voiceVolume,
  isVoiceMuted,
  hasPrevVoiceTrack,
  hasNextVoiceTrack,
  resolveSenderDisplayName,
  onOpenChatSearch,
  onCloseChatSearch,
  onChangeSearchQuery,
  onFocusSearchInput,
  onClearAppliedDateRange,
  onClearSearchInputs,
  onStepSearchMatch,
  onToggleCalendar,
  onSearchDropdownScroll,
  onSelectSearchResult,
  onToggleVoicePlay,
  onPrevVoice,
  onNextVoice,
  onCycleVoiceRate,
  onToggleVoiceMute,
  onChangeVoiceVolume,
  onJumpToPlayingVoice,
  onSeekPlayingVoice,
  onCloseVoicePlayer,
}) => {
  const headerIconTone = isDark
    ? "text-zinc-400 hover:bg-white/[0.06] hover:text-zinc-100"
    : "text-zinc-500 hover:bg-zinc-100 hover:text-zinc-900";

  return (
    <header className="pointer-events-none absolute inset-x-0 top-3 z-30 flex flex-col items-center px-4">
      {/* Верхняя планка ГС плавно раскрывает height: 0 <-> 50 и marginBottom: 0 <-> 6, поэтому шапка ниже скользит синхронно без единого рывка */}
      <AnimatePresence initial={false}>
        {activePlayingVoiceMessage && (
          <TopVoiceMediaPlayerBar
            isDark={isDark}
            trackKey={
              activePlayingVoiceMessage.voice_media_id ||
              activePlayingVoiceMessage.message_id_short
            }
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
            onTogglePlay={onToggleVoicePlay}
            onPrevVoice={onPrevVoice}
            onNextVoice={onNextVoice}
            onCyclePlaybackRate={onCycleVoiceRate}
            onToggleMute={onToggleVoiceMute}
            onChangeVolume={onChangeVoiceVolume}
            onJumpToMessage={onJumpToPlayingVoice}
            onSeekRatio={onSeekPlayingVoice}
            onClosePlayer={onCloseVoicePlayer}
          />
        )}
      </AnimatePresence>

      <div
        className={cn(
          "pointer-events-auto flex w-full max-w-[740px] items-center gap-3 overflow-hidden rounded-full border px-3.5 py-2 shadow-xl",
          isDark
            ? "border-zinc-800/90 bg-[#181820]"
            : "border-zinc-200/90 bg-white"
        )}
      >
        <motion.button
          type="button"
          onClick={() => {
            if (chatSearchOpen) {
              onCloseChatSearch();
            }
          }}
          whileHover={chatSearchOpen ? { scale: 1.05 } : undefined}
          whileTap={chatSearchOpen ? { scale: 0.92 } : undefined}
          transition={{ type: "spring", stiffness: 460, damping: 26 }}
          aria-label={
            chatSearchOpen ? "Закрыть поиск" : activePeerObj.display_name
          }
          className={cn(
            "relative flex h-10 w-10 shrink-0 items-center justify-center rounded-full bg-gradient-to-br text-sm font-bold text-white shadow-xs",
            avatarGradientFor(activePeerObj.username),
            chatSearchOpen ? "cursor-pointer" : "cursor-default"
          )}
        >
          {getInitials(activePeerObj.display_name || activePeerObj.username)}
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
                  initial={{ opacity: 0, scaleX: 0.42, filter: "blur(5px)" }}
                  animate={{ opacity: 1, scaleX: 1, filter: "blur(0px)" }}
                  exit={{ opacity: 0, scaleX: 0.52, filter: "blur(4px)" }}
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
                          onClick={onClearAppliedDateRange}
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
                    onFocus={onFocusSearchInput}
                    onChange={(e) => onChangeSearchQuery(e.target.value)}
                    onKeyDown={(e) => {
                      if (e.key === "Enter" && chatSearchResults.length > 0) {
                        e.preventDefault();
                        onStepSearchMatch(e.shiftKey ? "newer" : "older");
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
                          onClick={() => onStepSearchMatch("older")}
                          disabled={chatSearchResults.length === 0}
                          aria-label="Предыдущее совпадение"
                          className="flex h-7 w-7 items-center justify-center rounded-full text-zinc-400 transition-colors hover:bg-white/[0.08] hover:text-zinc-100 disabled:opacity-35 cursor-pointer"
                        >
                          <ChevronUp className="h-4 w-4" />
                        </motion.button>
                        <motion.button
                          type="button"
                          whileTap={{ scale: 0.86 }}
                          onClick={() => onStepSearchMatch("newer")}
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
                        onClearSearchInputs();
                      } else {
                        onCloseChatSearch();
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
                  onClick={onToggleCalendar}
                  aria-label="Поиск по дате или периоду"
                  className={cn(
                    "flex h-9 w-9 shrink-0 items-center justify-center rounded-full transition-colors cursor-pointer",
                    getCalendarBtnClasses(
                      calendarOpen || Boolean(appliedDateRange),
                      isDark
                    )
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
                    {isPeerRecordingVoice && (
                      <span className="font-medium text-sky-400">
                        записывает голосовое...
                      </span>
                    )}
                    {!isPeerRecordingVoice && isPeerTyping && (
                      <span className="font-medium text-sky-400">
                        печатает...
                      </span>
                    )}
                    {!isPeerRecordingVoice &&
                      !isPeerTyping &&
                      activePeerObj.is_online && (
                        <span className="font-medium text-emerald-400">
                          в сети
                        </span>
                      )}
                    {!isPeerRecordingVoice &&
                      !isPeerTyping &&
                      !activePeerObj.is_online &&
                      "был(а) недавно"}
                  </span>
                </div>

                <div className="flex shrink-0 items-center gap-1 pr-1">
                  <motion.button
                    type="button"
                    whileHover={{ scale: 1.08 }}
                    whileTap={{ scale: 0.9 }}
                    aria-label="Позвонить"
                    className={cn(
                      "flex h-9 w-9 items-center justify-center rounded-full transition-colors cursor-pointer",
                      headerIconTone
                    )}
                  >
                    <Phone className="h-5 w-5" />
                  </motion.button>
                  <motion.button
                    type="button"
                    whileHover={{ scale: 1.08 }}
                    whileTap={{ scale: 0.9 }}
                    onClick={onOpenChatSearch}
                    aria-label="Поиск в чате"
                    className={cn(
                      "flex h-9 w-9 items-center justify-center rounded-full transition-colors cursor-pointer",
                      headerIconTone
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
                      headerIconTone
                    )}
                  >
                    <MoreVertical className="h-5 w-5" />
                  </motion.button>
                </div>
              </motion.div>
            )}
          </AnimatePresence>
        </div>
      </div>

      <ChatSearchDropdown
        isDark={isDark}
        isOpen={chatSearchOpen && searchDropdownOpen}
        chatSearchQuery={chatSearchQuery}
        appliedDateRange={appliedDateRange}
        chatSearchResults={chatSearchResults}
        chatSearchLoading={chatSearchLoading}
        chatSearchLoadingMore={chatSearchLoadingMore}
        activeSearchMatchIdx={activeSearchMatchIdx}
        resolveSenderDisplayName={resolveSenderDisplayName}
        onScroll={onSearchDropdownScroll}
        onSelectResult={onSelectSearchResult}
      />
    </header>
  );
};

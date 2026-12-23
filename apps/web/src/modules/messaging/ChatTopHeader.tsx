import React from "react";
import { AnimatePresence, motion } from "framer-motion";
import { Search, Shield, ShieldCheck } from "lucide-react";
import {
  type ClientDecryptedMessageItem,
  type ClientDirectoryPeer,
} from "../../lib/protoWire";
import { cn } from "../../lib/utils";
import { ChatSearchBar } from "../search/ChatSearchBar";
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
  isPeerVerified: boolean;
  /** Не задано, пока ключи чата не загружены. */
  onOpenSafetyCode?: () => void;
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

function renderPeerStatus(
  peer: ClientDirectoryPeer,
  isTyping: boolean,
  isRecordingVoice: boolean,
): React.ReactNode {
  if (isRecordingVoice) {
    return <span className="font-medium text-sky-400">записывает голосовое...</span>;
  }
  if (isTyping) {
    return <span className="font-medium text-sky-400">печатает...</span>;
  }
  if (peer.is_online) {
    return <span className="font-medium text-emerald-400">в сети</span>;
  }
  return "был(а) недавно";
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
  isPeerVerified,
  onOpenSafetyCode,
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
  const SafetyIcon = isPeerVerified ? ShieldCheck : Shield;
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
              activePlayingVoiceMessage.message_id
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
              <ChatSearchBar
                key="header-search-mode"
                isDark={isDark}
                chatSearchQuery={chatSearchQuery}
                appliedDateRange={appliedDateRange}
                hasResults={chatSearchResults.length > 0}
                calendarOpen={calendarOpen}
                chatSearchInputRef={chatSearchInputRef}
                onCloseChatSearch={onCloseChatSearch}
                onChangeSearchQuery={onChangeSearchQuery}
                onFocusSearchInput={onFocusSearchInput}
                onClearAppliedDateRange={onClearAppliedDateRange}
                onClearSearchInputs={onClearSearchInputs}
                onStepSearchMatch={onStepSearchMatch}
                onToggleCalendar={onToggleCalendar}
              />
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
                    {renderPeerStatus(activePeerObj, isPeerTyping, isPeerRecordingVoice)}
                  </span>
                </div>

                <div className="flex shrink-0 items-center gap-1 pr-1">
                  {onOpenSafetyCode && (
                    <button
                      type="button"
                      onClick={onOpenSafetyCode}
                      aria-label="Код безопасности"
                      title="Код безопасности"
                      className={cn(
                        "flex h-9 w-9 items-center justify-center rounded-full transition-colors cursor-pointer",
                        isPeerVerified ? "text-emerald-400" : headerIconTone,
                      )}
                    >
                      <SafetyIcon className="h-5 w-5" />
                    </button>
                  )}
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

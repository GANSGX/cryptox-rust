import React, { useCallback, useEffect, useState } from "react";
import chatWallpaperMutedUrl from "../../assets/chat-wallpaper-muted.jpg";
import { type WallpaperVariant } from "../../components/TelegramPatternWallpapers";
import { cn } from "../../lib/utils";
import { ChatSidebarIsland } from "../directory/ChatSidebarIsland";
import { ChatCalendarModal } from "../search/ChatCalendarModal";
import { useChatMessageSearch } from "../search/useChatMessageSearch";
import { useVoicePlayback } from "../voice/useVoicePlayback";
import { useVoiceRecorder } from "../voice/useVoiceRecorder";
import { ChatComposerFooter } from "./ChatComposerFooter";
import { formatMessageSummaryLabel } from "./chatFormatters";
import { ChatMessageFeed } from "./ChatMessageFeed";
import { ChatTopHeader } from "./ChatTopHeader";
import { MessageOverlays } from "./MessageOverlays";
import { useChatMessageActions } from "./useChatMessageActions";
import { useChatScrollController } from "./useChatScrollController";
import { useRealtimeChatSync } from "./useRealtimeChatSync";

export interface MessengerWorkspaceProps {
  activeUsername: string;
  theme: "dark" | "light";
  wallpaper?: WallpaperVariant;
  onChangeWallpaper?: (w: WallpaperVariant) => void;
  onToggleTheme?: (e: React.MouseEvent<HTMLButtonElement>) => void;
  onSwitchAccount?: (username: string) => void;
  onLogout?: () => void;
}

export const MessengerWorkspace: React.FC<MessengerWorkspaceProps> = ({
  activeUsername,
  theme,
  onLogout,
}) => {
  const isDark = theme === "dark";

  const [selectedPeer, setSelectedPeer] = useState<string>("");
  const [searchQuery, setSearchQuery] = useState<string>("");

  const {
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
  } = useRealtimeChatSync(
    activeUsername,
    selectedPeer,
    searchQuery,
    onLogout,
  );

  const voicePlayback = useVoicePlayback(
    activeUsername,
    selectedPeer,
    messages,
  );

  const actions = useChatMessageActions({
    activeUsername,
    selectedPeer,
    playingVoiceMediaId: voicePlayback.playingVoiceMediaId,
    onCloseVoicePlayer: voicePlayback.handleCloseVoicePlayer,
    setActiveChatPeers,
    setMessages,
    setChatSummaries,
    loadChatHistory,
    sendWsTypingSignal,
  });

  const scroll = useChatScrollController({
    activeUsername,
    selectedPeer,
    messages,
    hasComposeBanner: Boolean(
      actions.replyingToMessage || actions.editingMessage,
    ),
  });

  const search = useChatMessageSearch({
    activeUsername,
    selectedPeer,
    messages,
    setMessages,
    suppressAutoScrollRef: scroll.suppressAutoScrollRef,
    findMessageBubbleElement: scroll.findMessageBubbleElement,
    scrollContainerToElement: scroll.scrollContainerToElement,
    pulseMessageHighlight: scroll.pulseMessageHighlight,
  });

  const voiceRecorder = useVoiceRecorder({
    activeUsername,
    selectedPeer,
    replyingToMessage: actions.replyingToMessage,
    formatMessageSummaryLabel,
    onStopAnyPlayback: voicePlayback.stopPlaybackOnly,
    onClearEditing: () => actions.setEditingMessage(null),
    onClearReplying: () => actions.setReplyingToMessage(null),
    onSendWsRecordingSignal: sendWsRecordingVoiceSignal,
    onRegisterLocalBlobUrl: voicePlayback.registerLocalVoiceBlobUrl,
    onOptimisticVoiceAppend: (peer, optimisticItem, summaryLabel, nowMs) => {
      setActiveChatPeers((prev) =>
        prev.includes(peer) ? prev : [peer, ...prev],
      );
      setMessages((prev) => [
        ...prev,
        { ...optimisticItem, ratchet_step: prev.length + 1 },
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
    },
    onReloadPeerHistory: (peer) => {
      void loadChatHistory(peer, false);
    },
  });

  useEffect(() => {
    if (selectedPeer) {
      scroll.resetPeerScrollState();
      actions.setContextMenu(null);
      actions.setReplyingToMessage(null);
      actions.setEditingMessage(null);
      void loadChatHistory(selectedPeer);
    }
  }, [selectedPeer, activeUsername, loadChatHistory]);

  useEffect(() => {
    const handleGlobalClick = () => actions.setContextMenu(null);
    const handleKeyDown = (ev: KeyboardEvent) => {
      if (ev.key !== "Escape") return;
      if (search.calendarOpen) {
        search.setCalendarOpen(false);
      } else if (actions.deleteModalMessage) {
        actions.setDeleteModalMessage(null);
      } else if (actions.contextMenu) {
        actions.setContextMenu(null);
      } else if (
        search.chatSearchOpen &&
        search.searchDropdownOpen &&
        search.chatSearchResults.length > 0
      ) {
        search.setSearchDropdownOpen(false);
      } else if (search.chatSearchOpen) {
        search.handleCloseChatSearch();
      } else if (actions.editingMessage) {
        actions.setEditingMessage(null);
        actions.setMessageInput("");
      } else if (actions.replyingToMessage) {
        actions.setReplyingToMessage(null);
      }
    };
    window.addEventListener("click", handleGlobalClick);
    window.addEventListener("keydown", handleKeyDown);
    return () => {
      window.removeEventListener("click", handleGlobalClick);
      window.removeEventListener("keydown", handleKeyDown);
    };
  }, [actions, search]);

  const resolveSenderDisplayName = useCallback(
    (uname: string): string => {
      if (!uname) return "";
      if (uname === activeUsername) return "Вы";
      const found = directoryPeers.find((p) => p.username === uname);
      return found?.display_name || uname;
    },
    [activeUsername, directoryPeers],
  );

  const handleSelectChat = (peerUsername: string) => {
    setActiveChatPeers((prev) =>
      prev.includes(peerUsername) ? prev : [peerUsername, ...prev],
    );
    setSelectedPeer(peerUsername);
    if (searchQuery.trim()) {
      setSearchQuery("");
    }
  };

  const activePeerObj = directoryPeers.find((p) => p.username === selectedPeer);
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
        isDark ? "bg-[#09090b] text-zinc-100" : "bg-[#f2f2f7] text-zinc-900",
      )}
    >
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

      <ChatSidebarIsland
        isDark={isDark}
        searchQuery={searchQuery}
        selectedPeer={selectedPeer}
        visibleChats={visibleChats}
        isInitialChatsLoaded={isInitialChatsLoaded}
        chatSummaries={chatSummaries}
        unreadByPeer={unreadByPeer}
        peerTyping={peerTyping}
        peerRecordingVoice={peerRecordingVoice}
        onChangeSearchQuery={setSearchQuery}
        onSelectChat={handleSelectChat}
      />

      <main className="relative z-10 flex h-full flex-1 flex-col overflow-clip">
        {!activePeerObj ? (
          <div className="relative z-10 flex flex-1 items-center justify-center p-6">
            <div
              className={cn(
                "rounded-full px-4 py-1.5 text-xs font-medium shadow-lg backdrop-blur-md",
                isDark
                  ? "bg-[#352942]/75 text-purple-100/90"
                  : "border border-zinc-200/90 bg-white/90 text-zinc-700",
              )}
            >
              Выберите, кому хотели бы написать
            </div>
          </div>
        ) : (
          <>
            <ChatTopHeader
              isDark={isDark}
              activePeerObj={activePeerObj}
              isPeerTyping={Boolean(peerTyping[activePeerObj.username])}
              isPeerRecordingVoice={Boolean(
                peerRecordingVoice[activePeerObj.username],
              )}
              chatSearchOpen={search.chatSearchOpen}
              searchDropdownOpen={search.searchDropdownOpen}
              chatSearchQuery={search.chatSearchQuery}
              appliedDateRange={search.appliedDateRange}
              chatSearchResults={search.chatSearchResults}
              chatSearchLoading={search.chatSearchLoading}
              chatSearchLoadingMore={search.chatSearchLoadingMore}
              activeSearchMatchIdx={search.activeSearchMatchIdx}
              calendarOpen={search.calendarOpen}
              chatSearchInputRef={search.chatSearchInputRef}
              activePlayingVoiceMessage={
                voicePlayback.activePlayingVoiceMessage
              }
              voicePlaybackTimeMs={voicePlayback.voicePlaybackTimeMs}
              voicePlaybackProgress={voicePlayback.voicePlaybackProgress}
              isVoiceAudioPlaying={voicePlayback.isVoiceAudioPlaying}
              voicePlaybackRate={voicePlayback.voicePlaybackRate}
              voiceVolume={voicePlayback.voiceVolume}
              isVoiceMuted={voicePlayback.isVoiceMuted}
              hasPrevVoiceTrack={voicePlayback.hasPrevVoiceTrack}
              hasNextVoiceTrack={voicePlayback.hasNextVoiceTrack}
              resolveSenderDisplayName={resolveSenderDisplayName}
              onOpenChatSearch={search.handleOpenChatSearch}
              onCloseChatSearch={search.handleCloseChatSearch}
              onChangeSearchQuery={(q) => {
                search.setChatSearchQuery(q);
                search.setSearchDropdownOpen(true);
              }}
              onFocusSearchInput={() => search.setSearchDropdownOpen(true)}
              onClearAppliedDateRange={() => {
                search.setAppliedDateRange(null);
                search.setSearchDropdownOpen(true);
              }}
              onClearSearchInputs={() => {
                search.setChatSearchQuery("");
                search.setAppliedDateRange(null);
                search.setChatSearchResults([]);
                search.setSearchDropdownOpen(true);
                search.chatSearchInputRef.current?.focus();
              }}
              onStepSearchMatch={search.stepSearchMatch}
              onToggleCalendar={() => search.setCalendarOpen((v) => !v)}
              onSearchDropdownScroll={search.handleSearchDropdownScroll}
              onSelectSearchResult={(item, idx) =>
                void search.jumpToSearchResult(item, idx, true)
              }
              onToggleVoicePlay={() => {
                if (voicePlayback.activePlayingVoiceMessage) {
                  void voicePlayback.playVoiceMessage(
                    voicePlayback.activePlayingVoiceMessage,
                  );
                }
              }}
              onPrevVoice={() => voicePlayback.handleStepVoiceTrack("prev")}
              onNextVoice={() => voicePlayback.handleStepVoiceTrack("next")}
              onCycleVoiceRate={voicePlayback.handleCycleVoicePlaybackRate}
              onToggleVoiceMute={voicePlayback.handleToggleVoiceMute}
              onChangeVoiceVolume={voicePlayback.handleChangeVoiceVolume}
              onJumpToPlayingVoice={() => {
                if (voicePlayback.activePlayingVoiceMessage) {
                  void search.jumpToSearchResult(
                    voicePlayback.activePlayingVoiceMessage,
                    undefined,
                    true,
                  );
                }
              }}
              onSeekPlayingVoice={(ratio) => {
                if (voicePlayback.activePlayingVoiceMessage) {
                  voicePlayback.handleSeekVoiceMessage(
                    voicePlayback.activePlayingVoiceMessage,
                    ratio,
                  );
                }
              }}
              onCloseVoicePlayer={voicePlayback.handleCloseVoicePlayer}
            />

            <ChatMessageFeed
              isDark={isDark}
              activeUsername={activeUsername}
              messages={messages}
              highlightedMessageId={scroll.highlightedMessageId}
              hasComposeBanner={Boolean(
                actions.replyingToMessage || actions.editingMessage,
              )}
              showScrollToBottom={scroll.showScrollToBottom}
              unseenBelowCount={scroll.unseenBelowCount}
              playingVoiceMediaId={voicePlayback.playingVoiceMediaId}
              isVoiceAudioPlaying={voicePlayback.isVoiceAudioPlaying}
              loadingVoiceMediaId={voicePlayback.loadingVoiceMediaId}
              loadingVoiceProgress={voicePlayback.loadingVoiceProgress}
              voicePlaybackProgress={voicePlayback.voicePlaybackProgress}
              voicePlaybackTimeMs={voicePlayback.voicePlaybackTimeMs}
              listenedVoiceIds={voicePlayback.listenedVoiceIds}
              messagesContainerRef={scroll.messagesContainerRef}
              messagesEndRef={scroll.messagesEndRef}
              resolveSenderDisplayName={resolveSenderDisplayName}
              onScroll={scroll.handleMessagesScroll}
              onScrollToBottom={() => scroll.scrollToBottom("smooth")}
              onContextMenuMessage={actions.handleMessageContextMenu}
              onDoubleClickReply={actions.handleStartReply}
              onClickQuotedMessage={scroll.scrollToQuotedMessage}
              onToggleVoicePlay={(m) => void voicePlayback.playVoiceMessage(m)}
              onSeekVoiceRatio={voicePlayback.handleSeekVoiceMessage}
            />

            <MessageOverlays
              isDark={isDark}
              activeUsername={activeUsername}
              peerDisplayName={activePeerObj.display_name}
              copiedToastVisible={actions.copiedToastVisible}
              contextMenu={actions.contextMenu}
              deleteModalMessage={actions.deleteModalMessage}
              deleteForEveryone={actions.deleteForEveryone}
              onStartReply={actions.handleStartReply}
              onStartEdit={actions.handleStartEdit}
              onCopyText={actions.handleCopyMessageText}
              onOpenDeleteModal={(msg) => {
                actions.setContextMenu(null);
                actions.setDeleteForEveryone(true);
                actions.setDeleteModalMessage(msg);
              }}
              onCloseDeleteModal={() => actions.setDeleteModalMessage(null)}
              onChangeDeleteForEveryone={actions.setDeleteForEveryone}
              onConfirmDelete={() => void actions.handleConfirmDeleteMessage()}
            />

            <ChatCalendarModal
              isDark={isDark}
              calendarOpen={search.calendarOpen}
              calendarSlideDir={search.calendarSlideDir}
              calendarViewDate={search.calendarViewDate}
              calendarMode={search.calendarMode}
              calStartDate={search.calStartDate}
              calEndDate={search.calEndDate}
              onClose={() => search.setCalendarOpen(false)}
              onStepMonth={(dir) => {
                search.setCalendarSlideDir(dir);
                search.setCalendarViewDate(
                  (d) => new Date(d.getFullYear(), d.getMonth() + dir, 1),
                );
              }}
              onChangeMode={(mode) => {
                search.setCalendarMode(mode);
                if (mode === "day") {
                  search.setCalEndDate(null);
                }
              }}
              onDayClick={search.handleCalendarDayClick}
              onApply={() => void search.handleApplyCalendar()}
            />

            <ChatComposerFooter
              isDark={isDark}
              messageInput={actions.messageInput}
              replyingToMessage={actions.replyingToMessage}
              editingMessage={actions.editingMessage}
              voiceRecorderState={voiceRecorder.voiceRecorderState}
              voiceElapsedMs={voiceRecorder.voiceElapsedMs}
              voicePreviewUrl={voiceRecorder.voicePreviewUrl}
              voiceLiveSamplesRef={voiceRecorder.voiceLiveSamplesRef}
              messageInputRef={actions.messageInputRef}
              resolveSenderDisplayName={resolveSenderDisplayName}
              onChangeInput={actions.handleInputTyping}
              onSubmitTextMessage={(ev) => void actions.handleSendMessage(ev)}
              onCancelBannerAction={() => {
                if (actions.editingMessage) {
                  actions.setEditingMessage(null);
                  actions.setMessageInput("");
                } else {
                  actions.setReplyingToMessage(null);
                }
              }}
              onStartVoiceRecording={() =>
                void voiceRecorder.handleStartVoiceRecording()
              }
              onPauseVoiceRecording={voiceRecorder.handlePauseVoiceRecording}
              onResumeVoiceRecording={voiceRecorder.handleResumeVoiceRecording}
              onCancelVoiceRecording={voiceRecorder.cancelVoiceRecording}
              onSendVoiceRecording={() =>
                void voiceRecorder.handleSendVoiceRecording()
              }
            />
          </>
        )}
      </main>
    </div>
  );
};

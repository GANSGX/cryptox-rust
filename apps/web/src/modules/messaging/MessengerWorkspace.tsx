import React, { useCallback, useEffect, useState } from "react";
import chatWallpaperMutedUrl from "../../assets/chat-wallpaper-muted.webp";
import { useNotice } from "../../lib/useNotice";
import { cn } from "../../lib/utils";
import { AttachmentNotices } from "../attachments/AttachmentNotices";
import { AttachmentPreviewModal } from "../attachments/AttachmentPreviewModal";
import { ImageLightbox, type LightboxState } from "../attachments/ImageLightbox";
import { useAttachmentComposer } from "../attachments/useAttachmentComposer";
import { useAttachmentDropPaste } from "../attachments/useAttachmentDropPaste";
import { useAttachmentSender } from "../attachments/useAttachmentSender";
import { ChatSidebarIsland } from "../directory/ChatSidebarIsland";
import { ChatCalendarModal } from "../search/ChatCalendarModal";
import { useChatMessageSearch } from "../search/useChatMessageSearch";
import { useVoicePlayback } from "../voice/useVoicePlayback";
import { useVoiceRecorder } from "../voice/useVoiceRecorder";
import { ChatBlockedNotice } from "./ChatBlockedNotice";
import { ChatComposerFooter } from "./ChatComposerFooter";
import { ChatMessageFeed } from "./ChatMessageFeed";
import { ChatTopHeader } from "./ChatTopHeader";
import { MessageOverlays } from "./MessageOverlays";
import { SafetyCodeModal } from "./SafetyCodeModal";
import { useChatMessageActions } from "./useChatMessageActions";
import { useChatSecurity } from "./useChatSecurity";
import { useChatScrollController } from "./useChatScrollController";
import { useEscapeKey } from "./useEscapeKey";
import { useRealtimeChatSync } from "./useRealtimeChatSync";

export interface MessengerWorkspaceProps {
  activeUsername: string;
  theme: "dark" | "light";
  onLogout: () => void;
}

export const MessengerWorkspace: React.FC<MessengerWorkspaceProps> = ({
  activeUsername,
  theme,
  onLogout,
}) => {
  const isDark = theme === "dark";
  const [selectedPeer, setSelectedPeer] = useState<string>("");
  const [searchQuery, setSearchQuery] = useState<string>("");
  const [lightboxState, setLightboxState] = useState<LightboxState | null>(null);

  const { notice, showNotice } = useNotice();

  const sync = useRealtimeChatSync(activeUsername, selectedPeer, searchQuery, showNotice);
  const { messages, hasOlder, loadOlder } = sync.history;
  const { peers } = sync.chatList;
  const security = useChatSecurity(selectedPeer);
  const voicePlayback = useVoicePlayback(selectedPeer, messages, showNotice);

  const actions = useChatMessageActions({
    activeUsername,
    selectedPeer,
    playingVoiceMediaId: voicePlayback.playingVoiceMediaId,
    onCloseVoicePlayer: voicePlayback.handleCloseVoicePlayer,
    sync,
    onError: showNotice,
  });
  const hasComposeBanner = Boolean(actions.replyingToMessage || actions.editingMessage);

  const handleLoadOlder = useCallback(() => void loadOlder(), [loadOlder]);
  const scroll = useChatScrollController({
    activeUsername,
    selectedPeer,
    messages,
    hasComposeBanner,
    hasOlder,
    onLoadOlder: handleLoadOlder,
  });

  const search = useChatMessageSearch({
    selectedPeer,
    messages,
    onLoadUntil: loadOlder,
    revealMessage: scroll.revealMessage,
  });

  const voiceRecorder = useVoiceRecorder({
    activeUsername,
    selectedPeer,
    replyingToMessage: actions.replyingToMessage,
    sending: sync.sending,
    onStopAnyPlayback: voicePlayback.stopPlaybackOnly,
    onClearEditing: () => actions.setEditingMessage(null),
    onClearReplying: () => actions.setReplyingToMessage(null),
    onSendRecordingSignal: sync.sendRecordingSignal,
    onRegisterLocalBlobUrl: voicePlayback.registerLocalVoiceBlobUrl,
    onError: showNotice,
  });

  const attachmentSender = useAttachmentSender({
    activeUsername,
    selectedPeer,
    replyingToMessage: actions.replyingToMessage,
    onClearReplying: () => actions.setReplyingToMessage(null),
    sending: sync.sending,
  });

  const attachmentComposer = useAttachmentComposer(
    attachmentSender.sendAttachment,
    Boolean(selectedPeer) && voiceRecorder.voiceRecorderState === "idle",
    showNotice,
  );

  const dropPaste = useAttachmentDropPaste(
    Boolean(selectedPeer) &&
      voiceRecorder.voiceRecorderState === "idle" &&
      !actions.editingMessage,
    (files) => void attachmentComposer.stageFiles(files, false),
  );

  useEffect(() => {
    scroll.resetPeerScrollState();
    actions.resetCompose();
  }, [selectedPeer]);

  useEscapeKey(actions, search, security);

  const resolveSenderDisplayName = useCallback(
    (uname: string): string => {
      if (!uname) return "";
      if (uname === activeUsername) return "Вы";
      return peers[uname]?.display_name || uname;
    },
    [activeUsername, peers],
  );

  const { calendar } = search;
  const activePeerObj = peers[selectedPeer];

  return (
    <div
      className={cn(
        "fixed inset-0 flex h-dvh w-full gap-3 overflow-clip select-none",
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
        visibleChats={sync.chatList.visibleChats}
        isInitialChatsLoaded={sync.chatList.isLoaded}
        chatSummaries={sync.chatList.chatSummaries}
        peerTyping={sync.activity.typing}
        peerRecordingVoice={sync.activity.recordingVoice}
        activeUsername={activeUsername}
        onLogout={onLogout}
        onChangeSearchQuery={setSearchQuery}
        onSelectChat={(uname) => {
          setSelectedPeer(uname);
          if (searchQuery.trim()) setSearchQuery("");
        }}
      />

      <main className="relative z-10 flex h-full flex-1 flex-col overflow-clip">
        {activePeerObj && security.isBlocked && (
          <ChatBlockedNotice isDark={isDark} peerDisplayName={activePeerObj.display_name} />
        )}
        {!activePeerObj && (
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
        )}
        {activePeerObj && !security.isBlocked && (
          <>
            <ChatTopHeader
              isDark={isDark}
              activePeerObj={activePeerObj}
              isPeerTyping={Boolean(sync.activity.typing[activePeerObj.username])}
              isPeerRecordingVoice={Boolean(sync.activity.recordingVoice[activePeerObj.username])}
              chatSearchOpen={search.chatSearchOpen}
              searchDropdownOpen={search.searchDropdownOpen}
              chatSearchQuery={search.chatSearchQuery}
              appliedDateRange={calendar.appliedDateRange}
              chatSearchResults={search.chatSearchResults}
              chatSearchLoading={search.chatSearchLoading}
              chatSearchLoadingMore={search.chatSearchLoadingMore}
              activeSearchMatchIdx={search.activeSearchMatchIdx}
              calendarOpen={calendar.isOpen}
              chatSearchInputRef={search.chatSearchInputRef}
              activePlayingVoiceMessage={voicePlayback.activePlayingVoiceMessage}
              voicePlaybackTimeMs={voicePlayback.voicePlaybackTimeMs}
              voicePlaybackProgress={voicePlayback.voicePlaybackProgress}
              isVoiceAudioPlaying={voicePlayback.isVoiceAudioPlaying}
              voicePlaybackRate={voicePlayback.voicePlaybackRate}
              voiceVolume={voicePlayback.voiceVolume}
              isVoiceMuted={voicePlayback.isVoiceMuted}
              hasPrevVoiceTrack={voicePlayback.hasPrevVoiceTrack}
              hasNextVoiceTrack={voicePlayback.hasNextVoiceTrack}
              resolveSenderDisplayName={resolveSenderDisplayName}
              isPeerVerified={security.isVerified}
              onOpenSafetyCode={security.safetyCode ? security.open : undefined}
              onOpenChatSearch={search.handleOpenChatSearch}
              onCloseChatSearch={search.handleCloseChatSearch}
              onChangeSearchQuery={(val) => {
                search.setChatSearchQuery(val);
                search.setSearchDropdownOpen(true);
              }}
              onFocusSearchInput={() => search.setSearchDropdownOpen(true)}
              onClearAppliedDateRange={() => {
                calendar.setAppliedDateRange(null);
                search.setSearchDropdownOpen(true);
              }}
              onClearSearchInputs={search.clearSearch}
              onStepSearchMatch={search.stepSearchMatch}
              onToggleCalendar={() => calendar.setIsOpen((v) => !v)}
              onSearchDropdownScroll={search.handleSearchDropdownScroll}
              onSelectSearchResult={(item, idx) =>
                void search.jumpToSearchResult(item, idx)
              }
              onToggleVoicePlay={() => {
                if (voicePlayback.activePlayingVoiceMessage) {
                  void voicePlayback.playVoiceMessage(voicePlayback.activePlayingVoiceMessage);
                }
              }}
              onPrevVoice={() => voicePlayback.handleStepVoiceTrack("prev")}
              onNextVoice={() => voicePlayback.handleStepVoiceTrack("next")}
              onCycleVoiceRate={voicePlayback.handleCycleVoicePlaybackRate}
              onToggleVoiceMute={voicePlayback.handleToggleVoiceMute}
              onChangeVoiceVolume={voicePlayback.handleChangeVoiceVolume}
              onJumpToPlayingVoice={() => {
                if (voicePlayback.activePlayingVoiceMessage) {
                  void search.jumpToMessage(
                    voicePlayback.activePlayingVoiceMessage.message_id,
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
              selectedPeer={selectedPeer}
              messages={messages}
              highlightedMessageId={scroll.highlightedMessageId}
              hasComposeBanner={hasComposeBanner}
              showScrollToBottom={scroll.showScrollToBottom}
              unseenBelowCount={scroll.unseenBelowCount}
              playingVoiceMediaId={voicePlayback.playingVoiceMediaId}
              isVoiceAudioPlaying={voicePlayback.isVoiceAudioPlaying}
              loadingVoiceMediaId={voicePlayback.loadingVoiceMediaId}
              loadingVoiceProgress={voicePlayback.loadingVoiceProgress}
              voicePlaybackProgress={voicePlayback.voicePlaybackProgress}
              voicePlaybackTimeMs={voicePlayback.voicePlaybackTimeMs}
              listenedVoiceIds={voicePlayback.listenedVoiceIds}
              attachmentUploadProgress={attachmentSender.uploadProgress}
              messagesContainerRef={scroll.messagesContainerRef}
              messagesEndRef={scroll.messagesEndRef}
              resolveSenderDisplayName={resolveSenderDisplayName}
              onScroll={scroll.handleMessagesScroll}
              onScrollToBottom={() => scroll.scrollToBottom("smooth")}
              onContextMenuMessage={actions.handleMessageContextMenu}
              onDoubleClickReply={actions.handleStartReply}
              onClickQuotedMessage={(id) => void search.jumpToMessage(id)}
              onToggleVoicePlay={(m) => void voicePlayback.playVoiceMessage(m)}
              onSeekVoiceRatio={voicePlayback.handleSeekVoiceMessage}
              onOpenLightbox={setLightboxState}
            />

            <AttachmentNotices
              isDark={isDark}
              isDragging={dropPaste.isDragging}
              notice={notice}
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
              calendarOpen={calendar.isOpen}
              calendarSlideDir={calendar.slideDir}
              calendarViewDate={calendar.viewDate}
              calendarMode={calendar.mode}
              calStartDate={calendar.startDate}
              calEndDate={calendar.endDate}
              onClose={() => calendar.setIsOpen(false)}
              onStepMonth={calendar.stepMonth}
              onChangeMode={calendar.changeMode}
              onDayClick={calendar.pickDay}
              onApply={calendar.apply}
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
                if (actions.editingMessage) actions.cancelEditing();
                else actions.setReplyingToMessage(null);
              }}
              onStartVoiceRecording={() => void voiceRecorder.handleStartVoiceRecording()}
              onPauseVoiceRecording={() => void voiceRecorder.handlePauseVoiceRecording()}
              onResumeVoiceRecording={voiceRecorder.handleResumeVoiceRecording}
              onCancelVoiceRecording={voiceRecorder.cancelVoiceRecording}
              onSendVoiceRecording={() => void voiceRecorder.handleSendVoiceRecording()}
              onFilesSelected={(files, asDoc) =>
                void attachmentComposer.stageFiles(files, asDoc)
              }
            />
          </>
        )}
      </main>

      <AttachmentPreviewModal
        isDark={isDark}
        attachment={attachmentComposer.current}
        queueLength={attachmentComposer.queueLength}
        peerDisplayName={activePeerObj?.display_name ?? ""}
        onToggleAsDocument={attachmentComposer.toggleCurrentAsDocument}
        onCancel={attachmentComposer.cancelCurrent}
        onSend={attachmentComposer.confirmCurrent}
      />

      <SafetyCodeModal
        isDark={isDark}
        peerDisplayName={activePeerObj?.display_name ?? ""}
        security={security}
      />

      <ImageLightbox state={lightboxState} onClose={() => setLightboxState(null)} />
    </div>
  );
};

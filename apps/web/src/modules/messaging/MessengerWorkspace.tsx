import React, { useCallback, useEffect, useState } from "react";
import chatWallpaperMutedUrl from "../../assets/chat-wallpaper-muted.webp";
import { useNotice } from "../../lib/useNotice";
import { cn } from "../../lib/utils";
import { AttachmentNotices } from "../attachments/AttachmentNotices";
import { AttachmentPreviewModal } from "../attachments/AttachmentPreviewModal";
import { MediaLightbox, type LightboxState } from "../attachments/MediaLightbox";
import { useAttachmentComposer } from "../attachments/useAttachmentComposer";
import { useAttachmentDropPaste } from "../attachments/useAttachmentDropPaste";
import { useAttachmentSender } from "../attachments/useAttachmentSender";
import { ChatSidebarIsland } from "../directory/ChatSidebarIsland";
import { ServiceChatView } from "../notices/ServiceChatView";
import { useLoginNotices } from "../notices/useLoginNotices";
import { MainMenu } from "../settings/MainMenu";
import { SettingsPanel } from "../settings/SettingsPanel";
import { useSettings } from "../settings/useSettings";
import { ChatCalendarModal } from "../search/ChatCalendarModal";
import { useChatMessageSearch } from "../search/useChatMessageSearch";
import { SERVICE_CHAT } from "../shared/serviceChat";
import { useVoicePlayback } from "../voice/useVoicePlayback";
import { useVoiceRecorder } from "../voice/useVoiceRecorder";
import { ChatBlockedNotice } from "./ChatBlockedNotice";
import { ChatComposerFooter } from "./ChatComposerFooter";
import { ChatMessageFeed } from "./ChatMessageFeed";
import { ChatHeader } from "./ChatHeader";
import { composeAction } from "./composeAction";
import { MessageOverlays } from "./MessageOverlays";
import { NoChatSelected } from "./NoChatSelected";
import { useChatMessageActions } from "./useChatMessageActions";
import { useIsChatBlocked } from "./useIsChatBlocked";
import { useChatsWithService } from "./useChatsWithService";
import { useChatScrollController } from "./useChatScrollController";
import { useEscapeKey } from "./useEscapeKey";
import { useForwarding } from "./useForwarding";
import { useRealtimeChatSync } from "./useRealtimeChatSync";

export interface MessengerWorkspaceProps {
  activeUsername: string;
  theme: "dark" | "light";
  onToggleTheme: (ev: React.MouseEvent<HTMLButtonElement>) => void;
  onSignedOut: () => void;
}

export const MessengerWorkspace: React.FC<MessengerWorkspaceProps> = ({
  activeUsername,
  theme,
  onToggleTheme,
  onSignedOut,
}) => {
  const isDark = theme === "dark";
  const [selectedPeer, setSelectedPeer] = useState<string>("");
  const [searchQuery, setSearchQuery] = useState<string>("");
  const [isServiceOpen, setIsServiceOpen] = useState(false);
  const [lightboxState, setLightboxState] = useState<LightboxState | null>(null);

  const { notice, showNotice } = useNotice();
  const { notice: toast, showNotice: showToast } = useNotice();

  const settings = useSettings(activeUsername);
  const login = useLoginNotices(isServiceOpen);
  const sync = useRealtimeChatSync({
    activeUsername,
    selectedPeer,
    searchQuery,
    onError: showNotice,
    onAccountChanged: () => {
      settings.account.refresh();
      void login.refresh();
    },
  });
  const listed = useChatsWithService(sync.chatList, login.inList, searchQuery);
  const { messages, hasOlder, loadOlder } = sync.history;
  const { peers } = sync.chatList;
  const isChatBlocked = useIsChatBlocked(selectedPeer);
  const voicePlayback = useVoicePlayback(selectedPeer, messages, showNotice);

  const actions = useChatMessageActions({
    activeUsername,
    selectedPeer,
    playingVoiceMediaId: voicePlayback.playingVoiceMediaId,
    onCloseVoicePlayer: voicePlayback.handleCloseVoicePlayer,
    sync,
    onToast: showToast,
    onError: showNotice,
  });

  const attachmentSender = useAttachmentSender({
    activeUsername,
    selectedPeer,
    replyingToMessage: actions.replyingToMessage,
    onClearReplying: () => actions.setReplyingToMessage(null),
    sending: sync.sending,
  });

  const forwarding = useForwarding({
    activeUsername,
    selectedPeer,
    sending: sync.sending,
    uploadAndSend: attachmentSender.uploadAndSend,
    displayNameOf: (uname) => peers[uname]?.display_name || uname,
    onOpenChat: setSelectedPeer,
    onSaved: () => showToast("Переслано в «Избранное»"),
  });

  const resolveSenderDisplayName = useCallback(
    (uname: string): string => {
      if (!uname) return "";
      if (uname === activeUsername) return "Вы";
      return peers[uname]?.display_name || uname;
    },
    [activeUsername, peers],
  );
  const action = composeAction(actions, forwarding, resolveSenderDisplayName);
  const hasComposeBanner = action !== null;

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

  useEscapeKey(actions, search, forwarding, settings);

  const { calendar } = search;
  const activePeerObj = peers[selectedPeer];
  const isSavedChat = selectedPeer === activeUsername;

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
        menu={<MainMenu isDark={isDark} settings={settings} onToggleTheme={onToggleTheme} />}
        overlay={<SettingsPanel isDark={isDark} settings={settings} onSignedOut={onSignedOut} />}
        isCovered={settings.screen !== null}
        activeUsername={activeUsername}
        searchQuery={searchQuery}
        selectedPeer={isServiceOpen ? SERVICE_CHAT : selectedPeer}
        visibleChats={listed.chats}
        chatNames={sync.chatList.chatNames}
        pinnedNames={sync.chatList.pinnedNames}
        isInitialChatsLoaded={sync.chatList.isLoaded}
        chatSummaries={listed.summaries}
        peerTyping={sync.activity.typing}
        peerRecordingVoice={sync.activity.recordingVoice}
        onChangeSearchQuery={setSearchQuery}
        onSelectChat={(uname) => {
          setIsServiceOpen(uname === SERVICE_CHAT);
          setSelectedPeer(uname === SERVICE_CHAT ? "" : uname);
          if (searchQuery.trim()) setSearchQuery("");
        }}
        onTogglePin={sync.chatList.togglePin}
      />

      <main className="relative z-10 flex h-full flex-1 flex-col overflow-clip">
        {activePeerObj && isChatBlocked && (
          <ChatBlockedNotice isDark={isDark} peerDisplayName={activePeerObj.display_name} />
        )}
        {isServiceOpen && <ServiceChatView isDark={isDark} login={login} />}
        {!activePeerObj && !isServiceOpen && <NoChatSelected isDark={isDark} />}
        {activePeerObj && !isChatBlocked && (
          <>
            <ChatHeader
              isDark={isDark}
              chat={activePeerObj}
              isSaved={isSavedChat}
              activity={sync.activity}
              search={search}
              voicePlayback={voicePlayback}
              resolveSenderDisplayName={resolveSenderDisplayName}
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
              selectedPeer={selectedPeer}
              chats={sync.chatList.allChats}
              toast={toast}
              actions={actions}
              forwarding={forwarding}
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
              action={action}
              voiceRecorderState={voiceRecorder.voiceRecorderState}
              voiceElapsedMs={voiceRecorder.voiceElapsedMs}
              voicePreviewUrl={voiceRecorder.voicePreviewUrl}
              voiceLiveSamplesRef={voiceRecorder.voiceLiveSamplesRef}
              messageInputRef={actions.messageInputRef}
              onChangeInput={actions.handleInputTyping}
              onSubmitTextMessage={(ev) => {
                // Свой текст начинает отправляться раньше, поэтому и стоит выше
                void actions.handleSendMessage(ev);
                if (action?.kind === "forward") void forwarding.sendDraft();
              }}
              onCancelBannerAction={() => {
                if (actions.editingMessage) actions.cancelEditing();
                else if (forwarding.message) forwarding.cancel();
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

      <MediaLightbox state={lightboxState} onClose={() => setLightboxState(null)} />
    </div>
  );
};

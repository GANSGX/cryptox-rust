import React from "react";
import type { ClientDirectoryPeer } from "../../lib/protoWire";
import type { useChatMessageSearch } from "../search/useChatMessageSearch";
import type { useVoicePlayback } from "../voice/useVoicePlayback";
import { ChatTopHeader } from "./ChatTopHeader";
import type { ChatSync } from "./useRealtimeChatSync";

export interface ChatHeaderProps {
  isDark: boolean;
  chat: ClientDirectoryPeer;
  isSaved: boolean;
  activity: ChatSync["activity"];
  search: ReturnType<typeof useChatMessageSearch>;
  voicePlayback: ReturnType<typeof useVoicePlayback>;
  resolveSenderDisplayName: (uname: string) => string;
}

/** Связывает шапку чата с поиском по нему и с проигрывателем голосовых. */
export const ChatHeader: React.FC<ChatHeaderProps> = ({
  isDark,
  chat,
  isSaved,
  activity,
  search,
  voicePlayback,
  resolveSenderDisplayName,
}) => {
  const { calendar } = search;
  return (
    <ChatTopHeader
      isDark={isDark}
      activePeerObj={chat}
      isSaved={isSaved}
      isPeerTyping={Boolean(activity.typing[chat.username])}
      isPeerRecordingVoice={Boolean(activity.recordingVoice[chat.username])}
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
      onSeekPlayingVoice={(ratio, isDragging) => {
        if (voicePlayback.activePlayingVoiceMessage) {
          voicePlayback.handleSeekVoiceMessage(
            voicePlayback.activePlayingVoiceMessage,
            ratio,
            isDragging,
          );
        }
      }}
      onCloseVoicePlayer={voicePlayback.handleCloseVoicePlayer}
    />
  );
};

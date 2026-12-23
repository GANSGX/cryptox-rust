import React from "react";
import { AnimatePresence, motion } from "framer-motion";
import { Check, CheckCheck, ChevronDown } from "lucide-react";
import { type ClientDecryptedMessageItem } from "../../lib/protoWire";
import { cn } from "../../lib/utils";
import { AttachmentBubbleContent } from "../attachments/AttachmentBubbleContent";
import { type LightboxState } from "../attachments/ImageLightbox";
import { VoiceMessageBubblePlayer } from "../voice/VoiceMessageBubblePlayer";
import {
  formatDateSeparatorLabel,
  formatShortTime,
  getBubbleShapeClasses,
  getReplyQuoteClasses,
  isGroupedWithAdjacent,
  isSameCalendarDay,
  stripVoiceEmojiPrefix,
} from "./chatFormatters";
import { isPendingId } from "./messageList";

export interface ChatMessageFeedProps {
  isDark: boolean;
  activeUsername: string;
  selectedPeer: string;
  messages: ClientDecryptedMessageItem[];
  highlightedMessageId: string;
  hasComposeBanner: boolean;
  showScrollToBottom: boolean;
  unseenBelowCount: number;
  playingVoiceMediaId: string;
  isVoiceAudioPlaying: boolean;
  loadingVoiceMediaId: string;
  loadingVoiceProgress: number;
  voicePlaybackProgress: number;
  voicePlaybackTimeMs: number;
  listenedVoiceIds: Record<string, boolean>;
  attachmentUploadProgress: Record<string, number>;
  messagesContainerRef: React.RefObject<HTMLDivElement | null>;
  messagesEndRef: React.RefObject<HTMLDivElement | null>;
  resolveSenderDisplayName: (uname: string) => string;
  onScroll: () => void;
  onScrollToBottom: () => void;
  onContextMenuMessage: (
    e: React.MouseEvent,
    msg: ClientDecryptedMessageItem,
  ) => void;
  onDoubleClickReply: (msg: ClientDecryptedMessageItem) => void;
  onClickQuotedMessage: (targetShortId: string) => void;
  onToggleVoicePlay: (msg: ClientDecryptedMessageItem) => void;
  onSeekVoiceRatio: (msg: ClientDecryptedMessageItem, ratio: number) => void;
  onOpenLightbox: (state: LightboxState) => void;
}

/**
 * Анимируется только новое сообщение: на длинной истории анимация всех строк тормозит.
 * Свое появляется еще до ответа сервера, поэтому подтвержденная копия уже не анимируется.
 */
function isFresh(msg: ClientDecryptedMessageItem, isMine: boolean): boolean {
  if (isMine) return isPendingId(msg.message_id);
  return Date.now() - msg.timestamp_ms < 5_000;
}

function getBubbleSurfaceClasses(isMine: boolean, isDark: boolean): string {
  if (isMine) return "bg-[#2b5278] text-white";
  if (isDark) return "border border-zinc-800/80 bg-[#181820]/95 text-zinc-100";
  return "border border-zinc-200/90 bg-white/95 text-zinc-900";
}

function getBubblePaddingClasses(msg: ClientDecryptedMessageItem): string {
  if (msg.attachment_media_id && msg.attachment_kind === "photo") {
    return "p-1";
  }
  return "px-4 py-2";
}

export const ChatMessageFeed: React.FC<ChatMessageFeedProps> = ({
  isDark,
  activeUsername,
  selectedPeer,
  messages,
  highlightedMessageId,
  hasComposeBanner,
  showScrollToBottom,
  unseenBelowCount,
  playingVoiceMediaId,
  isVoiceAudioPlaying,
  loadingVoiceMediaId,
  loadingVoiceProgress,
  voicePlaybackProgress,
  voicePlaybackTimeMs,
  listenedVoiceIds,
  attachmentUploadProgress,
  messagesContainerRef,
  messagesEndRef,
  resolveSenderDisplayName,
  onScroll,
  onScrollToBottom,
  onContextMenuMessage,
  onDoubleClickReply,
  onClickQuotedMessage,
  onToggleVoicePlay,
  onSeekVoiceRatio,
  onOpenLightbox,
}) => (
  <>
    <div
      ref={messagesContainerRef}
      onScroll={onScroll}
      style={{
        overflowAnchor: "none",
        maskImage:
          "linear-gradient(to bottom, rgba(0,0,0,0.12) 0px, rgba(0,0,0,0.48) 12px, black 24px, black calc(100% - 24px), rgba(0,0,0,0.48) calc(100% - 12px), rgba(0,0,0,0.12) 100%)",
        WebkitMaskImage:
          "linear-gradient(to bottom, rgba(0,0,0,0.12) 0px, rgba(0,0,0,0.48) 12px, black 24px, black calc(100% - 24px), rgba(0,0,0,0.48) calc(100% - 12px), rgba(0,0,0,0.12) 100%)",
      }}
      className={cn(
        "relative z-10 h-full w-full px-4",
        messages.length === 0 ? "overflow-hidden" : "overflow-y-auto",
      )}
    >
      <div className="mx-auto flex min-h-full w-full max-w-[740px] flex-col justify-end pt-[84px]">
        {messages.map((m, idx) => {
          const isMine = m.sender_username === activeUsername;
          const prevMsg = idx > 0 ? messages[idx - 1] : undefined;
          const nextMsg = idx + 1 < messages.length ? messages[idx + 1] : undefined;
          const showDateSeparator =
            !prevMsg || !isSameCalendarDay(prevMsg.timestamp_ms, m.timestamp_ms);
          const isFirstInGroup = showDateSeparator || !isGroupedWithAdjacent(prevMsg, m);
          const isLastInGroup = !isGroupedWithAdjacent(m, nextMsg);
          const bubbleShape = getBubbleShapeClasses(isMine, isFirstInGroup, isLastInGroup);
          const isHighlighted = highlightedMessageId === m.message_id;
          const isPhotoBubble = Boolean(
            m.attachment_media_id && m.attachment_kind === "photo",
          );

          return (
            <React.Fragment key={m.message_id}>
              {showDateSeparator && (
                <div className="my-3.5 flex items-center justify-center select-none">
                  <span
                    className={cn(
                      "rounded-full border px-3.5 py-1 text-[13px] font-medium shadow-sm backdrop-blur-md",
                      isDark
                        ? "border-zinc-800/80 bg-[#17171f]/80 text-zinc-300"
                        : "border-zinc-200/80 bg-white/85 text-zinc-600",
                    )}
                  >
                    {formatDateSeparatorLabel(m.timestamp_ms)}
                  </span>
                </div>
              )}

              <motion.div
                data-msg-short={m.message_id}
                initial={isFresh(m, isMine) ? { opacity: 0, y: 6, scale: 0.985 } : false}
                animate={
                  isHighlighted
                    ? { opacity: 1, y: 0, scale: [1, 1.022, 1] }
                    : { opacity: 1, y: 0, scale: 1 }
                }
                transition={{ duration: 0.28, ease: [0.22, 1, 0.36, 1] }}
                onContextMenu={(e) => onContextMenuMessage(e, m)}
                onDoubleClick={() => onDoubleClickReply(m)}
                className={cn(
                  "flex flex-col",
                  isMine ? "items-end" : "items-start",
                  isFirstInGroup ? "mt-2.5" : "mt-[3px]",
                )}
              >
                <div
                  className={cn(
                    "relative max-w-[540px] shadow-md backdrop-blur-md transition-all duration-300",
                    getBubblePaddingClasses(m),
                    bubbleShape,
                    getBubbleSurfaceClasses(isMine, isDark),
                    isHighlighted && "ring-2 ring-sky-400 shadow-lg shadow-sky-500/35",
                  )}
                >
                  {m.reply_to_text && (
                    <div className={cn(isPhotoBubble && "px-2 pt-1.5")}>
                      <button
                        type="button"
                        onClick={(ev) => {
                          ev.stopPropagation();
                          onClickQuotedMessage(m.reply_to_message_id);
                        }}
                        className={cn(
                          "mb-1.5 flex w-full flex-col rounded-r-lg border-l-2 py-1 pr-2.5 pl-2.5 text-left transition-colors cursor-pointer",
                          getReplyQuoteClasses(isMine, isDark),
                        )}
                      >
                        <span
                          className={cn(
                            "truncate text-[13px] font-semibold leading-tight",
                            isMine ? "text-sky-200" : "text-sky-400",
                          )}
                        >
                          {resolveSenderDisplayName(m.reply_to_sender)}
                        </span>
                        <span
                          className={cn(
                            "truncate text-[13.5px] leading-snug",
                            isMine ? "text-sky-100/85" : "text-zinc-400",
                          )}
                        >
                          {stripVoiceEmojiPrefix(m.reply_to_text)}
                        </span>
                      </button>
                    </div>
                  )}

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
                        isDark ? "text-[#181820]" : "text-white",
                      )}
                    >
                      <path
                        d="M 2 9.5 L 10 2 C 10 5.6 10.5 8.1 11.4 9.9 C 11.8 10.7 11.0 11.5 10.1 11.2 C 7.9 10.4 5.2 9.5 2 9.5 Z"
                        fill="currentColor"
                      />
                    </svg>
                  )}

                  {m.attachment_media_id && (
                    <AttachmentBubbleContent
                      message={m}
                      peerUsername={selectedPeer}
                      isMine={isMine}
                      isDark={isDark}
                      uploadRatio={attachmentUploadProgress[m.attachment_media_id]}
                      onOpenLightbox={onOpenLightbox}
                    />
                  )}

                  {!m.attachment_media_id && m.voice_media_id && (
                    <div className="flex items-end gap-2.5">
                      <VoiceMessageBubblePlayer
                        durationMs={m.voice_duration_ms ?? 0}
                        waveform={m.voice_waveform}
                        isMine={isMine}
                        isDark={isDark}
                        isPlaying={
                          playingVoiceMediaId === m.voice_media_id && isVoiceAudioPlaying
                        }
                        isLoadingChunks={loadingVoiceMediaId === m.voice_media_id}
                        downloadProgress={
                          loadingVoiceMediaId === m.voice_media_id ? loadingVoiceProgress : 0
                        }
                        playbackProgress={
                          playingVoiceMediaId === m.voice_media_id ? voicePlaybackProgress : 0
                        }
                        currentTimeMs={
                          playingVoiceMediaId === m.voice_media_id ? voicePlaybackTimeMs : 0
                        }
                        isUnlistened={!isMine && !listenedVoiceIds[m.voice_media_id]}
                        onTogglePlay={() => onToggleVoicePlay(m)}
                        onSeekRatio={(ratio) => onSeekVoiceRatio(m, ratio)}
                      />

                      <span
                        className={cn(
                          "mb-0.5 inline-flex shrink-0 select-none items-center gap-1 text-[11.5px] leading-none",
                          isMine ? "text-sky-100/75" : "text-zinc-400",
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
                  )}

                  {!m.attachment_media_id && !m.voice_media_id && (
                    <div className="text-[15.5px] leading-[1.35] whitespace-pre-wrap break-words">
                      <span className={cn(m.is_undecryptable && "italic opacity-70")}>
                        {m.decrypted_text}
                      </span>
                      <span
                        className={cn(
                          "float-right mt-2 ml-2.5 inline-flex translate-y-[2px] select-none items-center gap-1 text-[11.5px] leading-none",
                          isMine ? "text-sky-100/75" : "text-zinc-400",
                        )}
                      >
                        {m.is_edited && <span className="italic opacity-80">изм.</span>}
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
            "w-full shrink-0 transition-[height] duration-200",
            hasComposeBanner ? "h-[134px]" : "h-[76px]",
          )}
        />
      </div>
    </div>

    <AnimatePresence>
      {showScrollToBottom && messages.length > 0 && (
        <motion.button
          key="scroll-to-bottom-btn"
          type="button"
          onClick={onScrollToBottom}
          aria-label="Прокрутить вниз"
          initial={{ opacity: 0, scale: 0.7, y: 12 }}
          animate={{ opacity: 1, scale: 1, y: 0 }}
          exit={{ opacity: 0, scale: 0.7, y: 12 }}
          transition={{ type: "spring", stiffness: 420, damping: 26 }}
          whileTap={{ scale: 0.92 }}
          className={cn(
            "absolute bottom-[78px] left-1/2 z-20 ml-[322px] flex h-11 w-11 items-center justify-center rounded-full border shadow-xl backdrop-blur-xl transition-colors cursor-pointer",
            isDark
              ? "border-zinc-800/90 bg-[#17171f]/90 text-zinc-200 hover:bg-zinc-800/90"
              : "border-zinc-200/90 bg-white/95 text-zinc-700 hover:bg-zinc-100",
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
  </>
);

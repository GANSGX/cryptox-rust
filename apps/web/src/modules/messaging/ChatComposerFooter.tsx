import React from "react";
import { AnimatePresence, motion } from "framer-motion";
import { Mic, Pencil, Reply, X } from "lucide-react";
import { type ClientDecryptedMessageItem } from "../../lib/protoWire";
import { cn } from "../../lib/utils";
import { AttachMenuButton } from "../attachments/AttachMenuButton";
import { VoiceRecorderControls } from "../voice/VoiceRecorderControls";
import { type LiveWaveformSample } from "../voice/voiceFormatters";
import { formatMessageSummaryLabel } from "../shared/chatFormatters";
import { OrigamiPaperPlaneIcon } from "./OrigamiPaperPlaneIcon";

export interface ChatComposerFooterProps {
  isDark: boolean;
  messageInput: string;
  replyingToMessage: ClientDecryptedMessageItem | null;
  editingMessage: ClientDecryptedMessageItem | null;
  voiceRecorderState: "idle" | "recording" | "paused";
  voiceElapsedMs: number;
  voicePreviewUrl: string | null;
  voiceLiveSamplesRef: React.RefObject<LiveWaveformSample[]>;
  messageInputRef: React.RefObject<HTMLInputElement | null>;
  resolveSenderDisplayName: (uname: string) => string;
  onChangeInput: (val: string) => void;
  onSubmitTextMessage: (e: React.FormEvent) => void;
  onCancelBannerAction: () => void;
  onStartVoiceRecording: () => void;
  onPauseVoiceRecording: () => void;
  onResumeVoiceRecording: () => void;
  onCancelVoiceRecording: () => void;
  onSendVoiceRecording: () => void;
  onFilesSelected: (files: File[], asDocument: boolean) => void;
}

const BANNER_HEIGHT_SPRING = {
  type: "spring" as const,
  stiffness: 390,
  damping: 34,
  mass: 0.68,
};

export const ChatComposerFooter: React.FC<ChatComposerFooterProps> = ({
  isDark,
  messageInput,
  replyingToMessage,
  editingMessage,
  voiceRecorderState,
  voiceElapsedMs,
  voicePreviewUrl,
  voiceLiveSamplesRef,
  messageInputRef,
  resolveSenderDisplayName,
  onChangeInput,
  onSubmitTextMessage,
  onCancelBannerAction,
  onStartVoiceRecording,
  onPauseVoiceRecording,
  onResumeVoiceRecording,
  onCancelVoiceRecording,
  onSendVoiceRecording,
  onFilesSelected,
}) => {
  const showSendButton =
    voiceRecorderState !== "idle" || messageInput.trim().length > 0;
  const bannerTarget = editingMessage ?? replyingToMessage;
  const bannerPreviewText = bannerTarget
    ? formatMessageSummaryLabel(bannerTarget)
    : "";

  return (
    <footer className="pointer-events-none absolute inset-x-0 bottom-3 z-20 px-4">
      <div className="mx-auto flex w-full max-w-[740px] flex-col items-center">
        {/* Плашка Reply / Edit плавно раскрывает height и marginBottom без резкого прыжка */}
        <AnimatePresence initial={false}>
          {(replyingToMessage || editingMessage) && (
            <motion.div
              key="compose-action-banner-slot"
              initial={{ height: 0, marginBottom: 0, opacity: 0 }}
              animate={{ height: 50, marginBottom: 8, opacity: 1 }}
              exit={{ height: 0, marginBottom: 0, opacity: 0 }}
              transition={{
                height: BANNER_HEIGHT_SPRING,
                marginBottom: BANNER_HEIGHT_SPRING,
                opacity: { duration: 0.16, ease: "easeOut" },
              }}
              className="pointer-events-none flex w-full items-end overflow-visible"
            >
              <motion.div
                initial={{ y: 8, scale: 0.97 }}
                animate={{ y: 0, scale: 1 }}
                exit={{ y: 8, scale: 0.97 }}
                transition={BANNER_HEIGHT_SPRING}
                className={cn(
                  "pointer-events-auto flex h-[50px] w-full items-center justify-between gap-3 rounded-2xl border px-4 py-2 shadow-lg backdrop-blur-xl",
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
                      {bannerPreviewText}
                    </span>
                  </div>
                </div>

                <button
                  type="button"
                  aria-label="Отменить действие"
                  onClick={onCancelBannerAction}
                  className="rounded-full p-1 text-zinc-400 hover:bg-zinc-800/50 hover:text-zinc-200 cursor-pointer"
                >
                  <X className="h-4 w-4" />
                </button>
              </motion.div>
            </motion.div>
          )}
        </AnimatePresence>

        {/* Единая постоянная нижняя 52px капсула (не размонтируется при старте/отмене ГС) */}
        <form
          onSubmit={(ev) => {
            if (voiceRecorderState !== "idle") {
              ev.preventDefault();
              onSendVoiceRecording();
              return;
            }
            onSubmitTextMessage(ev);
          }}
          className="pointer-events-auto flex w-full items-center justify-center"
        >
          <div
            className={cn(
              "relative flex h-[52px] w-full items-center gap-1.5 overflow-hidden rounded-full border shadow-xl backdrop-blur-xl transition-[padding] duration-200",
              voiceRecorderState !== "idle" ? "pr-1.5 pl-2" : "pr-2 pl-2",
              isDark
                ? "border-zinc-800/90 bg-[#17171f]/94"
                : "border-zinc-200/90 bg-white/95"
            )}
          >
            {voiceRecorderState === "idle" && (
              <AttachMenuButton
                isDark={isDark}
                disabled={Boolean(editingMessage)}
                onFilesSelected={onFilesSelected}
              />
            )}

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
                    onCancel={onCancelVoiceRecording}
                    onPauseRecording={onPauseVoiceRecording}
                    onResumeRecording={onResumeVoiceRecording}
                  />
                ) : (
                  <motion.input
                    key="text-input-slot"
                    ref={messageInputRef}
                    type="text"
                    value={messageInput}
                    onChange={(e) => onChangeInput(e.target.value)}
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

            <div className="relative flex h-10 w-10 shrink-0 items-center justify-center">
              <AnimatePresence mode="popLayout" initial={false}>
                {showSendButton ? (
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
                    onClick={onStartVoiceRecording}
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
  );
};

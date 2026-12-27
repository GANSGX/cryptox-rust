import React from "react";
import { AnimatePresence, motion } from "framer-motion";
import { Mic } from "lucide-react";
import { cn } from "../../lib/utils";
import { AttachMenuButton } from "../attachments/AttachMenuButton";
import { VoiceRecorderControls } from "../voice/VoiceRecorderControls";
import { type LiveWaveformSample } from "../voice/voiceFormatters";
import { ComposeBanner, type ComposeAction } from "./ComposeBanner";
import { OrigamiPaperPlaneIcon } from "./OrigamiPaperPlaneIcon";

export interface ChatComposerFooterProps {
  isDark: boolean;
  messageInput: string;
  /** Ответ, правка или пересылка, которую отправит кнопка. */
  action: ComposeAction | null;
  voiceRecorderState: "idle" | "recording" | "paused";
  voiceElapsedMs: number;
  voicePreviewUrl: string | null;
  voiceLiveSamplesRef: React.RefObject<LiveWaveformSample[]>;
  messageInputRef: React.RefObject<HTMLInputElement | null>;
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

export const ChatComposerFooter: React.FC<ChatComposerFooterProps> = ({
  isDark,
  messageInput,
  action,
  voiceRecorderState,
  voiceElapsedMs,
  voicePreviewUrl,
  voiceLiveSamplesRef,
  messageInputRef,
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
    voiceRecorderState !== "idle" || messageInput.trim().length > 0 || action?.kind === "forward";

  return (
    <footer className="pointer-events-none absolute inset-x-0 bottom-3 z-20 px-4">
      <div className="mx-auto flex w-full max-w-[740px] flex-col items-center">
        <ComposeBanner isDark={isDark} action={action} onCancel={onCancelBannerAction} />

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
                disabled={action?.kind === "edit"}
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

import React from "react";
import { AnimatePresence, motion } from "framer-motion";
import { Loader2, Pause, Play } from "lucide-react";
import { cn } from "../../lib/utils";
import { formatVoiceDurationShort } from "../shared/chatFormatters";
import { useSeekDrag, type SeekHandler } from "./useSeekDrag";
import { ICON_MORPH_SPRING } from "./voiceFormatters";
import { BubbleWaveformCanvas } from "./WaveformCanvases";

export interface VoiceMessageBubblePlayerProps {
  durationMs: number;
  waveform?: Uint8Array;
  isMine: boolean;
  isDark: boolean;
  isPlaying: boolean;
  isLoadingChunks: boolean;
  downloadProgress: number;
  playbackProgress: number;
  currentTimeMs: number;
  isUnlistened: boolean;
  onTogglePlay: () => void;
  onSeekRatio: SeekHandler;
}

export const VoiceMessageBubblePlayer: React.FC<
  VoiceMessageBubblePlayerProps
> = ({
  durationMs,
  waveform,
  isMine,
  isDark,
  isPlaying,
  isLoadingChunks,
  downloadProgress,
  playbackProgress,
  currentTimeMs,
  isUnlistened,
  onTogglePlay,
  onSeekRatio,
}) => {
  const seek = useSeekDrag(playbackProgress, onSeekRatio);
  const isActiveTrack = isPlaying || playbackProgress > 0 || seek.isDragging;
  const effectiveRatio = isLoadingChunks ? downloadProgress : seek.ratio;
  const shownTimeMs = seek.isDragging ? seek.ratio * durationMs : currentTimeMs;

  return (
    <div className="flex items-center gap-3 py-0.5 select-none">
      <motion.button
        type="button"
        onClick={(e) => {
          e.stopPropagation();
          onTogglePlay();
        }}
        whileHover={{ scale: 1.05 }}
        whileTap={{ scale: 0.91 }}
        transition={ICON_MORPH_SPRING}
        aria-label={isPlaying ? "Пауза" : "Воспроизвести голосовое сообщение"}
        className={cn(
          "relative flex h-[44px] w-[44px] shrink-0 items-center justify-center rounded-full shadow-sm transition-colors cursor-pointer",
          isMine
            ? "bg-white text-[#2b5278] hover:bg-sky-50"
            : "bg-sky-500 text-white hover:bg-sky-400"
        )}
      >
        <AnimatePresence mode="popLayout" initial={false}>
          {isLoadingChunks && (
            <motion.span
              key="bubble-loading"
              initial={{ opacity: 0, scale: 0.4, filter: "blur(3px)" }}
              animate={{ opacity: 1, scale: 1, filter: "blur(0px)" }}
              exit={{ opacity: 0, scale: 0.4, filter: "blur(3px)" }}
              transition={ICON_MORPH_SPRING}
              className="flex items-center justify-center"
            >
              <Loader2 className="h-5 w-5 animate-spin" />
            </motion.span>
          )}
          {!isLoadingChunks && isPlaying && (
            <motion.span
              key="bubble-pause"
              initial={{
                opacity: 0,
                scale: 0.4,
                rotate: -20,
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
                scale: 0.4,
                rotate: 20,
                filter: "blur(3px)",
              }}
              transition={ICON_MORPH_SPRING}
              className="flex items-center justify-center"
            >
              <Pause className="h-5 w-5 fill-current" />
            </motion.span>
          )}
          {!isLoadingChunks && !isPlaying && (
            <motion.span
              key="bubble-play"
              initial={{
                opacity: 0,
                scale: 0.4,
                rotate: 20,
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
                scale: 0.4,
                rotate: -20,
                filter: "blur(3px)",
              }}
              transition={ICON_MORPH_SPRING}
              className="flex items-center justify-center"
            >
              <Play className="h-5 w-5 translate-x-[1.5px] fill-current" />
            </motion.span>
          )}
        </AnimatePresence>
      </motion.button>

      <div className="flex min-w-0 flex-col gap-1">
        <BubbleWaveformCanvas
          waveform={waveform}
          progressRatio={effectiveRatio}
          isActive={isActiveTrack || isLoadingChunks}
          isMine={isMine}
          isDark={isDark}
          sliderProps={seek.sliderProps}
        />

        <div
          className={cn(
            "inline-flex items-center gap-1.5 text-[12px] leading-none tabular-nums",
            isMine ? "text-sky-100/85" : "text-zinc-400"
          )}
        >
          <span>
            {isActiveTrack
              ? `${formatVoiceDurationShort(shownTimeMs)} / ${formatVoiceDurationShort(durationMs)}`
              : formatVoiceDurationShort(durationMs)}
          </span>
          {isUnlistened && !isActiveTrack && (
            <span
              title="Не прослушано"
              className={cn(
                "h-1.5 w-1.5 rounded-full",
                isMine ? "bg-sky-200" : "bg-sky-400"
              )}
            />
          )}
        </div>
      </div>
    </div>
  );
};

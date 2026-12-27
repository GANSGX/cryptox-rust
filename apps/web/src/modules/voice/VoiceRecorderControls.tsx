import React, { useEffect, useRef, useState } from "react";
import { AnimatePresence, motion } from "framer-motion";
import { Mic, Pause, Play, Trash2 } from "lucide-react";
import { cn } from "../../lib/utils";
import {
  formatVoiceRecorderTimer,
  ICON_MORPH_SPRING,
  type LiveWaveformSample,
} from "./voiceFormatters";
import { LiveRecordingWaveformCanvas } from "./WaveformCanvases";

export interface VoiceRecorderControlsProps {
  isDark: boolean;
  recorderState: "recording" | "paused";
  elapsedMs: number;
  samplesRef: React.RefObject<LiveWaveformSample[]>;
  previewBlobUrl: string | null;
  onCancel: () => void;
  onPauseRecording: () => void;
  onResumeRecording: () => void;
}

export const VoiceRecorderControls: React.FC<VoiceRecorderControlsProps> = ({
  isDark,
  recorderState,
  elapsedMs,
  samplesRef,
  previewBlobUrl,
  onCancel,
  onPauseRecording,
  onResumeRecording,
}) => {
  const previewAudioRef = useRef<HTMLAudioElement | null>(null);
  const previewRafRef = useRef<number>(0);
  const [isPreviewPlaying, setIsPreviewPlaying] = useState<boolean>(false);
  const [previewProgress, setPreviewProgress] = useState<number>(0);

  useEffect(() => {
    if (recorderState === "recording") {
      if (previewAudioRef.current) {
        previewAudioRef.current.pause();
      }
      if (previewRafRef.current) {
        window.cancelAnimationFrame(previewRafRef.current);
      }
      setIsPreviewPlaying(false);
      setPreviewProgress(0);
    }
  }, [recorderState]);

  useEffect(() => {
    return () => {
      if (previewRafRef.current) {
        window.cancelAnimationFrame(previewRafRef.current);
      }
      if (previewAudioRef.current) {
        previewAudioRef.current.pause();
        previewAudioRef.current = null;
      }
    };
  }, []);

  const startPreviewProgressRaf = (audio: HTMLAudioElement) => {
    const loop = () => {
      if (audio.paused) return;
      const dur =
        Number.isFinite(audio.duration) && audio.duration > 0
          ? audio.duration * 1000
          : Math.max(1, elapsedMs);
      setPreviewProgress(Math.min(1, (audio.currentTime * 1000) / dur));
      previewRafRef.current = window.requestAnimationFrame(loop);
    };
    previewRafRef.current = window.requestAnimationFrame(loop);
  };

  const playPreview = (audio: HTMLAudioElement) => {
    // Сразу, не дожидаясь звука: полоску могут потянуть, пока он ещё запускается
    setIsPreviewPlaying(true);
    audio.play().catch((err: unknown) => {
      // Запуск прервала сама перемотка, после неё звук пойдёт снова
      if (err instanceof DOMException && err.name === "AbortError") return;
      setIsPreviewPlaying(false);
    });
    startPreviewProgressRaf(audio);
  };

  const movePreviewTo = (audio: HTMLAudioElement, ratio: number) => {
    const durSec =
      Number.isFinite(audio.duration) && audio.duration > 0
        ? audio.duration
        : elapsedMs / 1000;
    audio.currentTime = ratio * durSec;
  };

  const togglePreviewPlay = () => {
    if (!previewBlobUrl) return;
    if (
      !previewAudioRef.current ||
      previewAudioRef.current.src !== previewBlobUrl
    ) {
      if (previewAudioRef.current) {
        previewAudioRef.current.pause();
      }
      const audio = new Audio(previewBlobUrl);
      audio.onended = () => {
        if (previewRafRef.current) {
          window.cancelAnimationFrame(previewRafRef.current);
        }
        setIsPreviewPlaying(false);
        setPreviewProgress(0);
      };
      // Место могли выбрать ещё до первого прослушивания
      movePreviewTo(audio, previewProgress);
      previewAudioRef.current = audio;
    }

    const audio = previewAudioRef.current;
    if (isPreviewPlaying) {
      audio.pause();
      if (previewRafRef.current) {
        window.cancelAnimationFrame(previewRafRef.current);
      }
      setIsPreviewPlaying(false);
    } else {
      playPreview(audio);
    }
  };

  const handleSeekPreview = (ratio: number, isDragging: boolean) => {
    setPreviewProgress(ratio);
    const audio = previewAudioRef.current;
    if (!audio) return;
    if (isDragging) {
      audio.pause();
      return;
    }
    if (isPreviewPlaying) playPreview(audio);
    movePreviewTo(audio, ratio);
  };

  return (
    <motion.div
      key="recorder-inner-controls"
      initial={{ opacity: 0 }}
      animate={{ opacity: 1 }}
      exit={{ opacity: 0 }}
      transition={{ duration: 0.16 }}
      className="flex min-w-0 flex-1 items-center gap-2"
    >
      <motion.button
        type="button"
        onClick={onCancel}
        initial={{ opacity: 0, scale: 0.35, rotate: -24, filter: "blur(4px)" }}
        animate={{ opacity: 1, scale: 1, rotate: 0, filter: "blur(0px)" }}
        exit={{ opacity: 0, scale: 0.35, rotate: -18, filter: "blur(4px)" }}
        whileHover={{ scale: 1.08 }}
        whileTap={{ scale: 0.88 }}
        transition={ICON_MORPH_SPRING}
        aria-label="Удалить голосовое сообщение"
        title="Отменить запись"
        className={cn(
          "flex h-9 w-9 shrink-0 items-center justify-center rounded-full text-rose-500 transition-colors cursor-pointer",
          isDark ? "hover:bg-rose-500/14" : "hover:bg-rose-50"
        )}
      >
        <Trash2 className="h-[19px] w-[19px] stroke-[1.9]" />
      </motion.button>

      <motion.div
        style={{ originX: 1 }}
        initial={{ opacity: 0, scaleX: 0.76, filter: "blur(5px)" }}
        animate={{ opacity: 1, scaleX: 1, filter: "blur(0px)" }}
        exit={{ opacity: 0, scaleX: 0.82, filter: "blur(4px)" }}
        transition={{
          type: "spring",
          stiffness: 430,
          damping: 31,
          mass: 0.62,
        }}
        className={cn(
          "flex h-[38px] min-w-0 flex-1 items-center gap-3 rounded-full px-3.5",
          isDark
            ? "bg-[#232736]/95 ring-1 ring-sky-400/12"
            : "bg-sky-500/10 ring-1 ring-sky-500/20"
        )}
      >
        <div className="relative flex h-6 w-6 shrink-0 items-center justify-center">
          <AnimatePresence mode="popLayout" initial={false}>
            {recorderState === "recording" ? (
              <motion.span
                key="rec-live-dot"
                initial={{ opacity: 0, scale: 0.3, filter: "blur(3px)" }}
                animate={{
                  opacity: [0.92, 0.42, 0.92],
                  scale: [1, 1.18, 1],
                  filter: "blur(0px)",
                }}
                exit={{ opacity: 0, scale: 0.3, filter: "blur(3px)" }}
                transition={{
                  opacity: {
                    duration: 1.15,
                    repeat: Infinity,
                    ease: "easeInOut",
                  },
                  scale: {
                    duration: 1.15,
                    repeat: Infinity,
                    ease: "easeInOut",
                  },
                  filter: { duration: 0.15 },
                }}
                className="h-2.5 w-2.5 rounded-full bg-rose-500 shadow-[0_0_8px_rgba(244,63,94,0.65)]"
              />
            ) : (
              <motion.button
                key="rec-preview-toggle"
                type="button"
                onClick={togglePreviewPlay}
                disabled={!previewBlobUrl}
                initial={{ opacity: 0, scale: 0.4, filter: "blur(3px)" }}
                animate={{ opacity: 1, scale: 1, filter: "blur(0px)" }}
                exit={{ opacity: 0, scale: 0.4, filter: "blur(3px)" }}
                whileTap={{ scale: 0.88 }}
                transition={ICON_MORPH_SPRING}
                aria-label={isPreviewPlaying ? "Пауза превью" : "Прослушать"}
                className="flex h-6 w-6 items-center justify-center rounded-full bg-sky-500 text-white shadow-xs disabled:opacity-40 cursor-pointer"
              >
                <AnimatePresence mode="popLayout" initial={false}>
                  {isPreviewPlaying ? (
                    <motion.span
                      key="prev-pause"
                      initial={{ opacity: 0, scale: 0.4 }}
                      animate={{ opacity: 1, scale: 1 }}
                      exit={{ opacity: 0, scale: 0.4 }}
                      transition={ICON_MORPH_SPRING}
                    >
                      <Pause className="h-3.5 w-3.5 fill-current" />
                    </motion.span>
                  ) : (
                    <motion.span
                      key="prev-play"
                      initial={{ opacity: 0, scale: 0.4 }}
                      animate={{ opacity: 1, scale: 1 }}
                      exit={{ opacity: 0, scale: 0.4 }}
                      transition={ICON_MORPH_SPRING}
                    >
                      <Play className="h-3.5 w-3.5 translate-x-[0.5px] fill-current" />
                    </motion.span>
                  )}
                </AnimatePresence>
              </motion.button>
            )}
          </AnimatePresence>
        </div>

        <LiveRecordingWaveformCanvas
          isDark={isDark}
          recorderState={recorderState}
          samplesRef={samplesRef}
          previewProgress={previewProgress}
          hasActivePreview={isPreviewPlaying || previewProgress > 0}
          onSeekPreview={handleSeekPreview}
        />

        <span
          className={cn(
            "shrink-0 text-[13.5px] font-medium tabular-nums select-none",
            isDark ? "text-zinc-100" : "text-zinc-800"
          )}
        >
          {formatVoiceRecorderTimer(elapsedMs)}
        </span>
      </motion.div>

      <div className="relative flex h-9 w-9 shrink-0 items-center justify-center">
        <AnimatePresence mode="popLayout" initial={false}>
          {recorderState === "recording" ? (
            <motion.button
              key="pause-rec-btn"
              type="button"
              onClick={onPauseRecording}
              initial={{
                opacity: 0,
                scale: 0.45,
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
                scale: 0.45,
                rotate: 18,
                filter: "blur(3px)",
              }}
              whileHover={{ scale: 1.08 }}
              whileTap={{ scale: 0.88 }}
              transition={ICON_MORPH_SPRING}
              aria-label="Приостановить запись"
              title="Пауза"
              className={cn(
                "flex h-9 w-9 items-center justify-center rounded-full transition-colors cursor-pointer",
                isDark
                  ? "text-zinc-100 hover:bg-white/[0.08]"
                  : "text-zinc-800 hover:bg-zinc-100"
              )}
            >
              <Pause className="h-[19px] w-[19px] fill-current stroke-[1.8]" />
            </motion.button>
          ) : (
            <motion.button
              key="resume-rec-btn"
              type="button"
              onClick={onResumeRecording}
              initial={{
                opacity: 0,
                scale: 0.45,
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
                scale: 0.45,
                rotate: 18,
                filter: "blur(3px)",
              }}
              whileHover={{ scale: 1.08 }}
              whileTap={{ scale: 0.88 }}
              transition={ICON_MORPH_SPRING}
              aria-label="Продолжить запись"
              title="Продолжить запись"
              className={cn(
                "flex h-9 w-9 items-center justify-center rounded-full text-rose-400 transition-colors cursor-pointer",
                isDark ? "hover:bg-rose-500/12" : "hover:bg-rose-50"
              )}
            >
              <Mic className="h-[19px] w-[19px]" />
            </motion.button>
          )}
        </AnimatePresence>
      </div>
    </motion.div>
  );
};

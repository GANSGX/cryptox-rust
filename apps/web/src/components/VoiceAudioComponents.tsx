import React, { useEffect, useRef, useState } from "react";
import { AnimatePresence, motion } from "framer-motion";
import { Loader2, Mic, Pause, Play, Trash2 } from "lucide-react";
import { cn } from "../lib/utils";

export const VOICE_WAVEFORM_BAR_COUNT = 64;

const FALLBACK_WAVEFORM_BARS: number[] = Array.from(
  { length: VOICE_WAVEFORM_BAR_COUNT },
  (_, i) => Math.round(45 + 95 * Math.abs(Math.sin(i * 0.37)))
);

export function pickSupportedVoiceMimeType(): string {
  if (typeof MediaRecorder === "undefined") {
    return "audio/webm";
  }
  const candidates = [
    "audio/webm;codecs=opus",
    "audio/ogg;codecs=opus",
    "audio/webm",
    "audio/mp4",
  ];
  for (const mime of candidates) {
    if (MediaRecorder.isTypeSupported(mime)) {
      return mime;
    }
  }
  return "";
}

/**
 * Форматирует таймер записи в точности как в Telegram Web: `0:05,28` (`M:SS,CC`).
 */
export function formatVoiceRecorderTimer(ms: number): string {
  const clamped = Math.max(0, Math.floor(ms));
  const totalSeconds = Math.floor(clamped / 1000);
  const minutes = Math.floor(totalSeconds / 60);
  const seconds = totalSeconds % 60;
  const centiseconds = Math.floor((clamped % 1000) / 10);
  return `${minutes}:${String(seconds).padStart(2, "0")},${String(centiseconds).padStart(2, "0")}`;
}

/**
 * Короткий формат длительности для баббла и списка чатов: `0:05`.
 */
export function formatVoiceDurationShort(ms: number): string {
  const totalSeconds = Math.max(0, Math.round(ms / 1000));
  const minutes = Math.floor(totalSeconds / 60);
  const seconds = totalSeconds % 60;
  return `${minutes}:${String(seconds).padStart(2, "0")}`;
}

export function formatVoiceByteSize(bytes: number): string {
  if (!bytes || bytes <= 0) return "";
  if (bytes < 1024) return `${bytes} Б`;
  if (bytes < 1024 * 1024) {
    return `${Math.max(1, Math.round(bytes / 1024))} КБ`;
  }
  return `${(bytes / (1024 * 1024)).toFixed(1)} МБ`;
}

/**
 * Сжимает массив амплитуд `0..1` произвольной длины в 64 квантованных столбика `0..255`
 * с перцептивной кривой, чтобы тишина оставалась аккуратными точками (`···`), а речь давала выразительные пики.
 */
export function quantizeWaveformTo64Bars(samples: number[]): Uint8Array {
  const out = new Uint8Array(VOICE_WAVEFORM_BAR_COUNT);
  if (samples.length === 0) {
    for (let i = 0; i < VOICE_WAVEFORM_BAR_COUNT; i++) {
      out[i] = 16;
    }
    return out;
  }

  let globalPeak = 0.04;
  for (const s of samples) {
    if (s > globalPeak) globalPeak = s;
  }

  for (let i = 0; i < VOICE_WAVEFORM_BAR_COUNT; i++) {
    const startIdx = Math.floor((i * samples.length) / VOICE_WAVEFORM_BAR_COUNT);
    const endIdx = Math.max(
      startIdx + 1,
      Math.floor(((i + 1) * samples.length) / VOICE_WAVEFORM_BAR_COUNT)
    );
    let bucketPeak = 0;
    for (let j = startIdx; j < endIdx && j < samples.length; j++) {
      if (samples[j] > bucketPeak) {
        bucketPeak = samples[j];
      }
    }
    const normalized = Math.min(1, bucketPeak / globalPeak);
    const shaped = normalized < 0.06 ? 0.04 : Math.pow(normalized, 0.74);
    out[i] = Math.max(8, Math.min(255, Math.round(shaped * 255)));
  }
  return out;
}

export function normalizeWaveformBytes(raw?: Uint8Array): number[] {
  if (!raw || raw.length === 0) {
    return FALLBACK_WAVEFORM_BARS;
  }
  if (raw.length === VOICE_WAVEFORM_BAR_COUNT) {
    return Array.from(raw);
  }
  const out: number[] = [];
  for (let i = 0; i < VOICE_WAVEFORM_BAR_COUNT; i++) {
    const idx = Math.min(
      raw.length - 1,
      Math.floor((i * raw.length) / VOICE_WAVEFORM_BAR_COUNT)
    );
    out.push(raw[idx]);
  }
  return out;
}

interface VoiceRecorderComposerBarProps {
  isDark: boolean;
  recorderState: "recording" | "paused";
  elapsedMs: number;
  liveBars: number[];
  previewBlobUrl: string | null;
  uploadedChunksCount: number;
  onCancel: () => void;
  onPauseRecording: () => void;
  onResumeRecording: () => void;
  onSendVoice: () => void;
  renderSendPlaneIcon: () => React.ReactNode;
}

/**
 * Нижняя капсула записи голосового сообщения в точном визуальном стиле Telegram Web:
 * `[🗑️] [ (• / ▶)  |||···|||||···|||   0:05,28 ] [ || / 🎤 ] [ ✈️ ]`
 */
export const VoiceRecorderComposerBar: React.FC<VoiceRecorderComposerBarProps> = ({
  isDark,
  recorderState,
  elapsedMs,
  liveBars,
  previewBlobUrl,
  onCancel,
  onPauseRecording,
  onResumeRecording,
  onSendVoice,
  renderSendPlaneIcon,
}) => {
  const previewAudioRef = useRef<HTMLAudioElement | null>(null);
  const waveformTrackRef = useRef<HTMLDivElement | null>(null);
  const [isPreviewPlaying, setIsPreviewPlaying] = useState<boolean>(false);
  const [previewProgress, setPreviewProgress] = useState<number>(0);

  useEffect(() => {
    if (recorderState === "recording") {
      if (previewAudioRef.current) {
        previewAudioRef.current.pause();
      }
      setIsPreviewPlaying(false);
      setPreviewProgress(0);
    }
  }, [recorderState]);

  useEffect(() => {
    return () => {
      if (previewAudioRef.current) {
        previewAudioRef.current.pause();
        previewAudioRef.current = null;
      }
    };
  }, []);

  const togglePreviewPlay = () => {
    if (!previewBlobUrl) return;
    if (!previewAudioRef.current || previewAudioRef.current.src !== previewBlobUrl) {
      if (previewAudioRef.current) {
        previewAudioRef.current.pause();
      }
      const audio = new Audio(previewBlobUrl);
      audio.ontimeupdate = () => {
        const dur =
          Number.isFinite(audio.duration) && audio.duration > 0
            ? audio.duration * 1000
            : Math.max(1, elapsedMs);
        setPreviewProgress(Math.min(1, (audio.currentTime * 1000) / dur));
      };
      audio.onended = () => {
        setIsPreviewPlaying(false);
        setPreviewProgress(0);
      };
      previewAudioRef.current = audio;
    }

    const audio = previewAudioRef.current;
    if (isPreviewPlaying) {
      audio.pause();
      setIsPreviewPlaying(false);
    } else {
      void audio.play().then(() => setIsPreviewPlaying(true)).catch(() => {});
    }
  };

  const handlePreviewScrub = (clientX: number) => {
    if (recorderState !== "paused" || !waveformTrackRef.current) return;
    const rect = waveformTrackRef.current.getBoundingClientRect();
    if (rect.width <= 0) return;
    const ratio = Math.max(0, Math.min(1, (clientX - rect.left) / rect.width));
    setPreviewProgress(ratio);
    const audio = previewAudioRef.current;
    if (audio) {
      const targetSec =
        Number.isFinite(audio.duration) && audio.duration > 0
          ? ratio * audio.duration
          : (ratio * elapsedMs) / 1000;
      audio.currentTime = Math.max(0, targetSec);
    }
  };

  // При активной записи показываем бегущую ленту последних 58 столбиков, на паузе — полную сводку всех 58 столбиков
  const DISPLAY_BARS = 58;
  const displayedBars: number[] = (() => {
    if (recorderState === "recording") {
      if (liveBars.length >= DISPLAY_BARS) {
        return liveBars.slice(liveBars.length - DISPLAY_BARS);
      }
      const pad = new Array<number>(DISPLAY_BARS - liveBars.length).fill(0.03);
      return [...pad, ...liveBars];
    }
    const q = quantizeWaveformTo64Bars(liveBars);
    const res: number[] = [];
    for (let i = 0; i < DISPLAY_BARS; i++) {
      const idx = Math.floor((i * q.length) / DISPLAY_BARS);
      res.push(q[idx] / 255);
    }
    return res;
  })();

  return (
    <motion.div
      key="voice-recorder-bar"
      initial={{ opacity: 0, scale: 0.97, y: 6 }}
      animate={{ opacity: 1, scale: 1, y: 0 }}
      exit={{ opacity: 0, scale: 0.97, y: 6 }}
      transition={{ type: "spring", stiffness: 450, damping: 30, mass: 0.6 }}
      className={cn(
        "pointer-events-auto relative flex h-[52px] w-full items-center gap-2 overflow-hidden rounded-full border pr-1.5 pl-2 shadow-xl backdrop-blur-xl",
        isDark
          ? "border-zinc-800/90 bg-[#17171f]/95"
          : "border-zinc-200/90 bg-white/95"
      )}
    >
      {/* 1. Левая красная кнопка удаления записи (Корзина как в ТГ) */}
      <motion.button
        type="button"
        onClick={onCancel}
        whileHover={{ scale: 1.08 }}
        whileTap={{ scale: 0.88 }}
        aria-label="Удалить голосовое сообщение"
        title="Отменить и удалить запись"
        className={cn(
          "flex h-9 w-9 shrink-0 items-center justify-center rounded-full text-rose-500 transition-colors cursor-pointer",
          isDark ? "hover:bg-rose-500/14" : "hover:bg-rose-50"
        )}
      >
        <Trash2 className="h-[20px] w-[20px] stroke-[1.9]" />
      </motion.button>

      {/* 2. Внутренняя тонированная капсула с пульсирующей точкой / превью, живой вейвформой и таймером `0:05,28` */}
      <div
        className={cn(
          "flex h-[38px] min-w-0 flex-1 items-center gap-3 rounded-full px-3.5 transition-colors",
          isDark
            ? "bg-[#242838]/95 ring-1 ring-sky-400/12"
            : "bg-sky-500/10 ring-1 ring-sky-500/20"
        )}
      >
        <AnimatePresence mode="wait" initial={false}>
          {recorderState === "recording" ? (
            <motion.span
              key="rec-live-dot"
              initial={{ scale: 0.4, opacity: 0 }}
              animate={{
                scale: [1, 1.22, 1],
                opacity: [0.95, 0.45, 0.95],
              }}
              exit={{ scale: 0.4, opacity: 0 }}
              transition={{
                duration: 1.15,
                repeat: Infinity,
                ease: "easeInOut",
              }}
              className="h-2.5 w-2.5 shrink-0 rounded-full bg-rose-500 shadow-[0_0_8px_rgba(244,63,94,0.65)]"
            />
          ) : (
            <motion.button
              key="rec-preview-btn"
              type="button"
              onClick={togglePreviewPlay}
              disabled={!previewBlobUrl}
              initial={{ scale: 0.5, opacity: 0 }}
              animate={{ scale: 1, opacity: 1 }}
              exit={{ scale: 0.5, opacity: 0 }}
              whileTap={{ scale: 0.88 }}
              aria-label={isPreviewPlaying ? "Пауза превью" : "Прослушать запись"}
              className="flex h-6 w-6 shrink-0 items-center justify-center rounded-full bg-sky-500 text-white shadow-xs disabled:opacity-40 cursor-pointer"
            >
              {isPreviewPlaying ? (
                <Pause className="h-3.5 w-3.5 fill-current" />
              ) : (
                <Play className="h-3.5 w-3.5 translate-x-[0.5px] fill-current" />
              )}
            </motion.button>
          )}
        </AnimatePresence>

        {/* Живая симметричная вейвформа (точки в тишине, пики на голосе, скраббинг на паузе) */}
        <div
          ref={waveformTrackRef}
          onPointerDown={(e) => {
            if (recorderState !== "paused") return;
            e.currentTarget.setPointerCapture(e.pointerId);
            handlePreviewScrub(e.clientX);
          }}
          onPointerMove={(e) => {
            if (
              recorderState === "paused" &&
              e.currentTarget.hasPointerCapture(e.pointerId)
            ) {
              handlePreviewScrub(e.clientX);
            }
          }}
          className={cn(
            "flex h-[26px] min-w-0 flex-1 items-center justify-between gap-[2px] overflow-hidden",
            recorderState === "paused" ? "cursor-pointer" : "cursor-default"
          )}
        >
          {displayedBars.map((amp, idx) => {
            const clampedAmp = Math.max(0.03, Math.min(1, amp));
            const heightPx = Math.max(3, Math.round(3 + clampedAmp * 20));
            const barRatio = idx / Math.max(1, displayedBars.length - 1);
            const isPlayedInPreview =
              recorderState === "recording" ||
              !isPreviewPlaying && previewProgress === 0 ||
              barRatio <= previewProgress;

            let barColorClass = "bg-sky-400";
            if (!isPlayedInPreview) {
              barColorClass = isDark ? "bg-sky-400/30" : "bg-sky-600/25";
            } else if (!isDark) {
              barColorClass = "bg-sky-500";
            }

            return (
              <span
                key={`rec-bar-${idx}`}
                style={{ height: `${heightPx}px` }}
                className={cn(
                  "w-[2.5px] shrink-0 rounded-full transition-[height,background-color] duration-75",
                  barColorClass
                )}
              />
            );
          })}
        </div>

        {/* Точный таймер с сотыми долями секунды `0:05,28` */}
        <span
          className={cn(
            "shrink-0 text-[13.5px] font-medium tabular-nums select-none",
            isDark ? "text-zinc-100" : "text-zinc-800"
          )}
        >
          {formatVoiceRecorderTimer(elapsedMs)}
        </span>
      </div>

      {/* 3. Кнопка Паузы `||` (или Продолжения записи `🎤` на паузе) */}
      <AnimatePresence mode="wait" initial={false}>
        {recorderState === "recording" ? (
          <motion.button
            key="pause-rec-btn"
            type="button"
            onClick={onPauseRecording}
            initial={{ opacity: 0, scale: 0.6, rotate: -12 }}
            animate={{ opacity: 1, scale: 1, rotate: 0 }}
            exit={{ opacity: 0, scale: 0.6, rotate: 12 }}
            whileHover={{ scale: 1.08 }}
            whileTap={{ scale: 0.88 }}
            transition={{ type: "spring", stiffness: 460, damping: 26 }}
            aria-label="Приостановить запись"
            title="Пауза (предпрослушивание)"
            className={cn(
              "flex h-9 w-9 shrink-0 items-center justify-center rounded-full transition-colors cursor-pointer",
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
            initial={{ opacity: 0, scale: 0.6, rotate: 12 }}
            animate={{ opacity: 1, scale: 1, rotate: 0 }}
            exit={{ opacity: 0, scale: 0.6, rotate: -12 }}
            whileHover={{ scale: 1.08 }}
            whileTap={{ scale: 0.88 }}
            transition={{ type: "spring", stiffness: 460, damping: 26 }}
            aria-label="Продолжить запись"
            title="Продолжить запись голоса"
            className={cn(
              "flex h-9 w-9 shrink-0 items-center justify-center rounded-full text-rose-400 transition-colors cursor-pointer",
              isDark ? "hover:bg-rose-500/12" : "hover:bg-rose-50"
            )}
          >
            <Mic className="h-[19px] w-[19px]" />
          </motion.button>
        )}
      </AnimatePresence>

      {/* 4. Круглая акцентная кнопка отправки с самолётиком */}
      <motion.button
        type="button"
        onClick={onSendVoice}
        whileHover={{ scale: 1.05 }}
        whileTap={{ scale: 0.9 }}
        aria-label="Отправить голосовое сообщение"
        className="flex h-10 w-10 shrink-0 items-center justify-center overflow-hidden rounded-full bg-sky-500 text-white shadow-md transition-colors hover:bg-sky-400 cursor-pointer"
      >
        {renderSendPlaneIcon()}
      </motion.button>
    </motion.div>
  );
};

interface VoiceMessageBubblePlayerProps {
  mediaId: string;
  durationMs: number;
  totalBytes: number;
  waveform?: Uint8Array;
  isMine: boolean;
  isDark: boolean;
  isPlaying: boolean;
  isLoadingChunks: boolean;
  downloadProgress: number;
  playbackProgress: number;
  currentTimeMs: number;
  playbackRate: 1 | 1.5 | 2;
  isUnlistened: boolean;
  onTogglePlay: () => void;
  onSeekRatio: (ratio: number) => void;
  onCyclePlaybackRate: () => void;
}

function getVoiceBarColor(
  isFilled: boolean,
  isMine: boolean,
  isDark: boolean
): string {
  if (isMine) {
    return isFilled ? "bg-white" : "bg-sky-200/35";
  }
  if (isFilled) {
    return "bg-sky-400";
  }
  return isDark ? "bg-zinc-600/70" : "bg-zinc-300";
}

function getSpeedPillClasses(isMine: boolean, isDark: boolean): string {
  if (isMine) {
    return "bg-white/20 text-white hover:bg-white/30";
  }
  if (isDark) {
    return "bg-sky-500/20 text-sky-300 hover:bg-sky-500/30";
  }
  return "bg-sky-100 text-sky-700 hover:bg-sky-200";
}

/**
 * Встроенный в баббл плеер голосового сообщения с 64-полосной интерактивной вейвформой,
 * поддержкой перетаскивания ползунка (scrubbing), индикатором непрослушанности и кнопкой `1x / 1.5x / 2x`.
 */
export const VoiceMessageBubblePlayer: React.FC<VoiceMessageBubblePlayerProps> = ({
  durationMs,
  totalBytes,
  waveform,
  isMine,
  isDark,
  isPlaying,
  isLoadingChunks,
  downloadProgress,
  playbackProgress,
  currentTimeMs,
  playbackRate,
  isUnlistened,
  onTogglePlay,
  onSeekRatio,
  onCyclePlaybackRate,
}) => {
  const trackRef = useRef<HTMLDivElement | null>(null);
  const bars = normalizeWaveformBytes(waveform);
  const isActiveTrack = isPlaying || playbackProgress > 0;

  const seekFromClientX = (clientX: number) => {
    const el = trackRef.current;
    if (!el) return;
    const rect = el.getBoundingClientRect();
    if (rect.width <= 0) return;
    const ratio = Math.max(0, Math.min(1, (clientX - rect.left) / rect.width));
    onSeekRatio(ratio);
  };

  return (
    <div className="flex min-w-[248px] sm:min-w-[276px] items-center gap-3 py-0.5 select-none">
      {/* Круглая кнопка Play / Pause / Загрузка чанков */}
      <motion.button
        type="button"
        onClick={(e) => {
          e.stopPropagation();
          onTogglePlay();
        }}
        whileHover={{ scale: 1.05 }}
        whileTap={{ scale: 0.91 }}
        aria-label={isPlaying ? "Пауза" : "Воспроизвести голосовое сообщение"}
        className={cn(
          "relative flex h-11 w-11 shrink-0 items-center justify-center rounded-full shadow-sm transition-colors cursor-pointer",
          isMine
            ? "bg-white text-[#2b5278] hover:bg-sky-50"
            : "bg-sky-500 text-white hover:bg-sky-400"
        )}
      >
        <AnimatePresence mode="wait" initial={false}>
          {isLoadingChunks && (
            <motion.span
              key="voice-loading"
              initial={{ opacity: 0, scale: 0.6 }}
              animate={{ opacity: 1, scale: 1 }}
              exit={{ opacity: 0, scale: 0.6 }}
              className="flex items-center justify-center"
            >
              <Loader2 className="h-5 w-5 animate-spin" />
            </motion.span>
          )}
          {!isLoadingChunks && isPlaying && (
            <motion.span
              key="voice-pause"
              initial={{ opacity: 0, scale: 0.55 }}
              animate={{ opacity: 1, scale: 1 }}
              exit={{ opacity: 0, scale: 0.55 }}
              transition={{ type: "spring", stiffness: 480, damping: 28 }}
              className="flex items-center justify-center"
            >
              <Pause className="h-5 w-5 fill-current" />
            </motion.span>
          )}
          {!isLoadingChunks && !isPlaying && (
            <motion.span
              key="voice-play"
              initial={{ opacity: 0, scale: 0.55 }}
              animate={{ opacity: 1, scale: 1 }}
              exit={{ opacity: 0, scale: 0.55 }}
              transition={{ type: "spring", stiffness: 480, damping: 28 }}
              className="flex items-center justify-center"
            >
              <Play className="h-5 w-5 translate-x-[1.5px] fill-current" />
            </motion.span>
          )}
        </AnimatePresence>
      </motion.button>

      {/* Правая колонка: 64-полосная вейвформа + строка длительности и скорости `1x / 1.5x / 2x` */}
      <div className="flex min-w-0 flex-1 flex-col gap-1">
        <div
          ref={trackRef}
          onClick={(e) => e.stopPropagation()}
          onPointerDown={(e) => {
            e.stopPropagation();
            e.currentTarget.setPointerCapture(e.pointerId);
            seekFromClientX(e.clientX);
          }}
          onPointerMove={(e) => {
            if (e.currentTarget.hasPointerCapture(e.pointerId)) {
              seekFromClientX(e.clientX);
            }
          }}
          className="flex h-[26px] w-full items-center justify-between gap-[2px] cursor-pointer touch-none"
        >
          {bars.map((val, idx) => {
            const norm = Math.max(0.04, Math.min(1, val / 255));
            const heightPx = Math.max(3, Math.round(3 + norm * 20));
            const ratio = idx / Math.max(1, bars.length - 1);
            const activeRatio = isLoadingChunks
              ? downloadProgress
              : playbackProgress;
            const isFilled = isActiveTrack && ratio <= activeRatio;

            return (
              <span
                key={`vb-${idx}`}
                style={{ height: `${heightPx}px` }}
                className={cn(
                  "w-[2.5px] shrink-0 rounded-full transition-colors duration-100",
                  getVoiceBarColor(isFilled, isMine, isDark)
                )}
              />
            );
          })}
        </div>

        <div className="flex items-center justify-between gap-2 text-[11.5px] leading-none">
          <div
            className={cn(
              "inline-flex items-center gap-1.5 tabular-nums",
              isMine ? "text-sky-100/85" : "text-zinc-400"
            )}
          >
            <span>
              {isActiveTrack
                ? `${formatVoiceDurationShort(currentTimeMs)} / ${formatVoiceDurationShort(durationMs)}`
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
            {!isActiveTrack && totalBytes > 0 && (
              <span className="opacity-70">· {formatVoiceByteSize(totalBytes)}</span>
            )}
          </div>

          <AnimatePresence initial={false}>
            {isActiveTrack && (
              <motion.button
                key="speed-rate-pill"
                type="button"
                initial={{ opacity: 0, scale: 0.75 }}
                animate={{ opacity: 1, scale: 1 }}
                exit={{ opacity: 0, scale: 0.75 }}
                whileTap={{ scale: 0.88 }}
                onClick={(e) => {
                  e.stopPropagation();
                  onCyclePlaybackRate();
                }}
                className={cn(
                  "rounded-md px-1.5 py-0.5 text-[10.5px] font-bold tracking-tight transition-colors cursor-pointer",
                  getSpeedPillClasses(isMine, isDark)
                )}
              >
                {playbackRate}×
              </motion.button>
            )}
          </AnimatePresence>
        </div>
      </div>
    </div>
  );
};

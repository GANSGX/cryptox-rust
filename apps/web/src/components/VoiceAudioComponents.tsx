import React, { useEffect, useRef, useState } from "react";
import { AnimatePresence, motion } from "framer-motion";
import {
  FastForward,
  Loader2,
  Mic,
  Pause,
  Play,
  Rewind,
  Trash2,
  Volume1,
  Volume2,
  VolumeX,
  X,
} from "lucide-react";
import { cn } from "../lib/utils";

export const VOICE_WAVEFORM_BAR_COUNT = 64;
export const LIVE_SAMPLE_INTERVAL_MS = 45;

export interface LiveWaveformSample {
  amp: number;
  bornPerfMs: number;
}

const FALLBACK_WAVEFORM_BARS: number[] = Array.from(
  { length: VOICE_WAVEFORM_BAR_COUNT },
  (_, i) => Math.round(42 + 95 * Math.abs(Math.sin(i * 0.39)))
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
 * Короткий формат длительности для баббла чата: `0:05` или `2:53`.
 */
export function formatVoiceDurationShort(ms: number): string {
  const totalSeconds = Math.max(0, Math.floor(ms / 1000));
  const minutes = Math.floor(totalSeconds / 60);
  const seconds = totalSeconds % 60;
  return `${minutes}:${String(seconds).padStart(2, "0")}`;
}

/**
 * Формат времени для верхней плашки плеера как в ТГ: `00:02` (`MM:SS`).
 */
export function formatTopPlayerElapsed(ms: number): string {
  const totalSeconds = Math.max(0, Math.floor(ms / 1000));
  const minutes = Math.floor(totalSeconds / 60);
  const seconds = totalSeconds % 60;
  return `${String(minutes).padStart(2, "0")}:${String(seconds).padStart(2, "0")}`;
}

/**
 * Форматирует дату отправки ГС для верхней плашки плеера: `Сегодня в 17:19` / `Вчера в 17:19` / `1 дек в 17:19`.
 */
export function formatVoiceSentTimestampLabel(tsMs: number): string {
  if (!tsMs) return "";
  const d = new Date(tsMs);
  const now = new Date();
  const timePart = d.toLocaleTimeString("ru-RU", {
    hour: "2-digit",
    minute: "2-digit",
  });

  const sameDay =
    d.getFullYear() === now.getFullYear() &&
    d.getMonth() === now.getMonth() &&
    d.getDate() === now.getDate();
  if (sameDay) {
    return `Сегодня в ${timePart}`;
  }

  const yesterday = new Date(now);
  yesterday.setDate(now.getDate() - 1);
  const isYesterday =
    d.getFullYear() === yesterday.getFullYear() &&
    d.getMonth() === yesterday.getMonth() &&
    d.getDate() === yesterday.getDate();
  if (isYesterday) {
    return `Вчера в ${timePart}`;
  }

  const datePart = d.toLocaleDateString("ru-RU", {
    day: "numeric",
    month: "short",
  });
  return `${datePart} в ${timePart}`;
}

/**
 * Квантует живые отсчёты амплитуды `0..1` в 64 аккуратных столбика `0..255` для хранения в Protobuf.
 */
export function quantizeWaveformTo64Bars(
  samples: LiveWaveformSample[]
): Uint8Array {
  const out = new Uint8Array(VOICE_WAVEFORM_BAR_COUNT);
  if (samples.length === 0) {
    out.fill(14);
    return out;
  }

  let globalPeak = 0.05;
  for (const s of samples) {
    if (s.amp > globalPeak) {
      globalPeak = s.amp;
    }
  }

  for (let i = 0; i < VOICE_WAVEFORM_BAR_COUNT; i++) {
    const startIdx = Math.floor(
      (i * samples.length) / VOICE_WAVEFORM_BAR_COUNT
    );
    const endIdx = Math.max(
      startIdx + 1,
      Math.floor(((i + 1) * samples.length) / VOICE_WAVEFORM_BAR_COUNT)
    );
    let bucketSum = 0;
    let bucketMax = 0;
    let count = 0;
    for (let j = startIdx; j < endIdx && j < samples.length; j++) {
      const v = samples[j].amp;
      bucketSum += v;
      if (v > bucketMax) bucketMax = v;
      count += 1;
    }
    const avg = count > 0 ? bucketSum / count : 0;
    const combined = bucketMax * 0.68 + avg * 0.32;
    const norm = Math.min(1, combined / globalPeak);
    const shaped = norm < 0.055 ? 0.03 : Math.pow(norm, 0.78);
    out[i] = Math.max(6, Math.min(255, Math.round(shaped * 255)));
  }
  return out;
}

function resampleBytesToBarCount(
  raw: Uint8Array | undefined,
  targetCount: number
): number[] {
  const source =
    raw && raw.length > 0 ? Array.from(raw) : FALLBACK_WAVEFORM_BARS;
  const out: number[] = [];
  for (let i = 0; i < targetCount; i++) {
    const pos = (i * (source.length - 1)) / Math.max(1, targetCount - 1);
    const lo = Math.floor(pos);
    const hi = Math.min(source.length - 1, lo + 1);
    const frac = pos - lo;
    const interp = source[lo] * (1 - frac) + source[hi] * frac;
    out.push(interp / 255);
  }
  return out;
}

const ICON_MORPH_SPRING = {
  type: "spring" as const,
  stiffness: 520,
  damping: 32,
  mass: 0.5,
};

/**
 * HiDPI `<canvas>` живой вейвформы записи (60/120 FPS):
 * рисует идеально скруглённые антиалиасинговые штрихи (`ctx.lineCap = "round"`) и круглые точки тишины
 * с плавным субпиксельным скольжением справа налево без квадратов и рывков.
 */
const LiveRecordingWaveformCanvas: React.FC<{
  isDark: boolean;
  recorderState: "recording" | "paused";
  samplesRef: React.RefObject<LiveWaveformSample[]>;
  previewProgress: number;
  hasActivePreview: boolean;
  onScrubPreview: (ratio: number) => void;
}> = ({
  isDark,
  recorderState,
  samplesRef,
  previewProgress,
  hasActivePreview,
  onScrubPreview,
}) => {
  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const containerRef = useRef<HTMLDivElement | null>(null);

  useEffect(() => {
    let rafId = 0;

    const renderFrame = () => {
      const canvas = canvasRef.current;
      const wrap = containerRef.current;
      if (canvas && wrap) {
        const cssW = Math.max(40, wrap.clientWidth);
        const cssH = 26;
        const dpr = Math.min(3, window.devicePixelRatio || 1);
        const targetW = Math.round(cssW * dpr);
        const targetH = Math.round(cssH * dpr);
        if (canvas.width !== targetW || canvas.height !== targetH) {
          canvas.width = targetW;
          canvas.height = targetH;
        }

        const ctx = canvas.getContext("2d");
        if (ctx) {
          ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
          ctx.clearRect(0, 0, cssW, cssH);

          const barWidth = 2.2;
          const step = 4.8;
          const centerY = cssH / 2;
          const maxHalfH = (cssH - 4) / 2;
          const activeColor = isDark ? "#60a5fa" : "#0284c7";
          const mutedColor = isDark
            ? "rgba(96, 165, 250, 0.30)"
            : "rgba(2, 132, 199, 0.26)";

          ctx.lineWidth = barWidth;
          ctx.lineCap = "round";

          const samples = samplesRef.current ?? [];
          const nowPerf = performance.now();

          if (recorderState === "recording") {
            const lastSample =
              samples.length > 0 ? samples[samples.length - 1] : null;
            const dt = lastSample
              ? Math.min(
                  LIVE_SAMPLE_INTERVAL_MS,
                  Math.max(0, nowPerf - lastSample.bornPerfMs)
                )
              : 0;
            const subPixelShift = (dt / LIVE_SAMPLE_INTERVAL_MS) * step;
            const maxVisible = Math.ceil(cssW / step) + 2;

            ctx.strokeStyle = activeColor;
            ctx.beginPath();
            for (let k = 0; k < maxVisible; k++) {
              const x = cssW - 2 - k * step - subPixelShift;
              if (x < -barWidth) break;
              const sampleIdx = samples.length - 1 - k;
              let halfH = 0.12;
              if (sampleIdx >= 0) {
                const s = samples[sampleIdx];
                const age = Math.max(0, nowPerf - s.bornPerfMs);
                const t = Math.min(1, age / 135);
                const ease = 1 - Math.pow(1 - t, 3);
                const amp = s.amp < 0.045 ? 0 : Math.min(1, Math.pow(s.amp, 0.78));
                halfH = Math.max(0.12, amp * ease * maxHalfH);
              }
              ctx.moveTo(x, centerY - halfH);
              ctx.lineTo(x, centerY + halfH);
            }
            ctx.stroke();
          } else {
            // На паузе рисуем полную сводку всех записанных отсчётов с подсветкой прогресса предпрослушивания
            const numBars = Math.max(12, Math.floor((cssW - 4) / step));
            const q64 = quantizeWaveformTo64Bars(samples);
            const bars = resampleBytesToBarCount(q64, numBars);

            for (let i = 0; i < numBars; i++) {
              const x = 2 + i * step;
              const ratio = i / Math.max(1, numBars - 1);
              const isFilled = !hasActivePreview || ratio <= previewProgress;
              const val = bars[i];
              const halfH = val < 0.05 ? 0.12 : Math.max(0.12, val * maxHalfH);

              ctx.strokeStyle = isFilled ? activeColor : mutedColor;
              ctx.beginPath();
              ctx.moveTo(x, centerY - halfH);
              ctx.lineTo(x, centerY + halfH);
              ctx.stroke();
            }
          }
        }
      }

      if (recorderState === "recording") {
        rafId = window.requestAnimationFrame(renderFrame);
      }
    };

    renderFrame();
    return () => {
      if (rafId) {
        window.cancelAnimationFrame(rafId);
      }
    };
  }, [hasActivePreview, isDark, previewProgress, recorderState, samplesRef]);

  const scrubAt = (clientX: number) => {
    if (recorderState !== "paused" || !containerRef.current) return;
    const rect = containerRef.current.getBoundingClientRect();
    if (rect.width <= 0) return;
    const ratio = Math.max(0, Math.min(1, (clientX - rect.left) / rect.width));
    onScrubPreview(ratio);
  };

  return (
    <div
      ref={containerRef}
      onPointerDown={(e) => {
        if (recorderState !== "paused") return;
        e.currentTarget.setPointerCapture(e.pointerId);
        scrubAt(e.clientX);
      }}
      onPointerMove={(e) => {
        if (
          recorderState === "paused" &&
          e.currentTarget.hasPointerCapture(e.pointerId)
        ) {
          scrubAt(e.clientX);
        }
      }}
      className={cn(
        "relative flex h-[26px] min-w-0 flex-1 items-center overflow-hidden touch-none",
        recorderState === "paused" ? "cursor-pointer" : "cursor-default"
      )}
    >
      <canvas ref={canvasRef} className="block h-[26px] w-full" />
    </div>
  );
};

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

/**
 * Внутренняя начинка нижней капсулы при записи голосового сообщения
 * (рендерится внутри единой постоянной 52px капсулы футера для бесшовного морфинга без мигания).
 */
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
      void audio
        .play()
        .then(() => {
          setIsPreviewPlaying(true);
          startPreviewProgressRaf(audio);
        })
        .catch(() => {});
    }
  };

  const handleScrubPreview = (ratio: number) => {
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

  return (
    <motion.div
      key="recorder-inner-controls"
      initial={{ opacity: 0 }}
      animate={{ opacity: 1 }}
      exit={{ opacity: 0 }}
      transition={{ duration: 0.16 }}
      className="flex min-w-0 flex-1 items-center gap-2"
    >
      {/* Левая кнопка корзины с мягким пружинным разворотом */}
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

      {/* Внутренняя тонированная капсула вейвформы и таймера `0:05,28` */}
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
                  opacity: { duration: 1.15, repeat: Infinity, ease: "easeInOut" },
                  scale: { duration: 1.15, repeat: Infinity, ease: "easeInOut" },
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
          onScrubPreview={handleScrubPreview}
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

      {/* Бесшовная кнопка Пауза `||` <-> Дозапись `🎤` (`mode="popLayout"`, без пустого кадра!) */}
      <div className="relative flex h-9 w-9 shrink-0 items-center justify-center">
        <AnimatePresence mode="popLayout" initial={false}>
          {recorderState === "recording" ? (
            <motion.button
              key="pause-rec-btn"
              type="button"
              onClick={onPauseRecording}
              initial={{ opacity: 0, scale: 0.45, rotate: -18, filter: "blur(3px)" }}
              animate={{ opacity: 1, scale: 1, rotate: 0, filter: "blur(0px)" }}
              exit={{ opacity: 0, scale: 0.45, rotate: 18, filter: "blur(3px)" }}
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
              initial={{ opacity: 0, scale: 0.45, rotate: -18, filter: "blur(3px)" }}
              animate={{ opacity: 1, scale: 1, rotate: 0, filter: "blur(0px)" }}
              exit={{ opacity: 0, scale: 0.45, rotate: 18, filter: "blur(3px)" }}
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

/**
 * HiDPI `<canvas>` вейвформы внутри баббла сообщения:
 * плавные антиалиасинговые округлые вертикальные штрихи как в Telegram Desktop/Web с 60/120fps заливкой прогресса.
 */
const BubbleWaveformCanvas: React.FC<{
  waveform?: Uint8Array;
  progressRatio: number;
  isActive: boolean;
  isMine: boolean;
  isDark: boolean;
  onSeekRatio: (ratio: number) => void;
}> = ({ waveform, progressRatio, isActive, isMine, isDark, onSeekRatio }) => {
  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const wrapRef = useRef<HTMLDivElement | null>(null);

  useEffect(() => {
    const canvas = canvasRef.current;
    const wrap = wrapRef.current;
    if (!canvas || !wrap) return;

    const cssW = Math.max(120, wrap.clientWidth || 196);
    const cssH = 24;
    const dpr = Math.min(3, window.devicePixelRatio || 1);
    const targetW = Math.round(cssW * dpr);
    const targetH = Math.round(cssH * dpr);
    if (canvas.width !== targetW || canvas.height !== targetH) {
      canvas.width = targetW;
      canvas.height = targetH;
    }

    const ctx = canvas.getContext("2d");
    if (!ctx) return;

    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    ctx.clearRect(0, 0, cssW, cssH);

    const barWidth = 2.1;
    const step = 4.2;
    const numBars = Math.max(24, Math.floor((cssW - 2) / step));
    const bars = resampleBytesToBarCount(waveform, numBars);

    let filledColor = "#38bdf8";
    let unplayedColor = "rgba(113, 113, 122, 0.55)";
    if (isMine) {
      filledColor = "#ffffff";
      unplayedColor = "rgba(186, 230, 253, 0.36)";
    } else if (!isDark) {
      filledColor = "#0284c7";
      unplayedColor = "rgba(161, 161, 170, 0.45)";
    }

    ctx.lineWidth = barWidth;
    ctx.lineCap = "round";

    const bottomY = cssH - 2;
    const maxBarSpan = cssH - 5;

    for (let i = 0; i < numBars; i++) {
      const x = 1.5 + i * step;
      const barPos = i / Math.max(1, numBars - 1);
      const val = bars[i];
      const span = val < 0.05 ? 0.2 : Math.max(0.2, val * maxBarSpan);

      const isFilled = isActive && barPos <= progressRatio;
      ctx.strokeStyle = isFilled ? filledColor : unplayedColor;
      ctx.beginPath();
      ctx.moveTo(x, bottomY - span);
      ctx.lineTo(x, bottomY);
      ctx.stroke();
    }
  }, [isActive, isDark, isMine, progressRatio, waveform]);

  const seekFromClientX = (clientX: number) => {
    const el = wrapRef.current;
    if (!el) return;
    const rect = el.getBoundingClientRect();
    if (rect.width <= 0) return;
    const ratio = Math.max(0, Math.min(1, (clientX - rect.left) / rect.width));
    onSeekRatio(ratio);
  };

  return (
    <div
      ref={wrapRef}
      role="slider"
      tabIndex={0}
      aria-label="Позиция голосового сообщения"
      aria-valuemin={0}
      aria-valuemax={100}
      aria-valuenow={Math.round(progressRatio * 100)}
      onKeyDown={(e) => {
        if (e.key === "ArrowRight") {
          e.preventDefault();
          onSeekRatio(Math.min(1, progressRatio + 0.05));
        } else if (e.key === "ArrowLeft") {
          e.preventDefault();
          onSeekRatio(Math.max(0, progressRatio - 0.05));
        }
      }}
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
      className="relative h-[24px] w-[188px] sm:w-[212px] outline-none cursor-pointer touch-none"
    >
      <canvas ref={canvasRef} className="block h-[24px] w-full" />
    </div>
  );
};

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
  onSeekRatio: (ratio: number) => void;
}

/**
 * Плеер голосового сообщения внутри баббла чата (строго как в Telegram Web:
 * круглая кнопка с бесшовным морфингом Play/Pause, HiDPI Canvas вейвформа и таймер `2:53 / 5:07` без лишних кнопок).
 */
export const VoiceMessageBubblePlayer: React.FC<VoiceMessageBubblePlayerProps> = ({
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
  const isActiveTrack = isPlaying || playbackProgress > 0;
  const effectiveRatio = isLoadingChunks ? downloadProgress : playbackProgress;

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
              initial={{ opacity: 0, scale: 0.4, rotate: -20, filter: "blur(3px)" }}
              animate={{ opacity: 1, scale: 1, rotate: 0, filter: "blur(0px)" }}
              exit={{ opacity: 0, scale: 0.4, rotate: 20, filter: "blur(3px)" }}
              transition={ICON_MORPH_SPRING}
              className="flex items-center justify-center"
            >
              <Pause className="h-5 w-5 fill-current" />
            </motion.span>
          )}
          {!isLoadingChunks && !isPlaying && (
            <motion.span
              key="bubble-play"
              initial={{ opacity: 0, scale: 0.4, rotate: 20, filter: "blur(3px)" }}
              animate={{ opacity: 1, scale: 1, rotate: 0, filter: "blur(0px)" }}
              exit={{ opacity: 0, scale: 0.4, rotate: -20, filter: "blur(3px)" }}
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
          onSeekRatio={onSeekRatio}
        />

        <div
          className={cn(
            "inline-flex items-center gap-1.5 text-[12px] leading-none tabular-nums",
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
        </div>
      </div>
    </div>
  );
};

export interface TopVoiceMediaPlayerBarProps {
  isDark: boolean;
  senderDisplayName: string;
  sentTimestampMs: number;
  currentTimeMs: number;
  playbackProgress: number;
  isPlaying: boolean;
  playbackRate: 1 | 1.5 | 2;
  volume: number;
  isMuted: boolean;
  hasPrevVoice: boolean;
  hasNextVoice: boolean;
  onTogglePlay: () => void;
  onPrevVoice: () => void;
  onNextVoice: () => void;
  onCyclePlaybackRate: () => void;
  onToggleMute: () => void;
  onChangeVolume: (vol: number) => void;
  onJumpToMessage: () => void;
  onSeekRatio: (ratio: number) => void;
  onClosePlayer: () => void;
}

/**
 * Верхняя плавающая капсула проигрывания голосового сообщения над шапкой чата (1-в-1 Telegram Web):
 * `[⏪] [⏸/▶] [⏩]   Имя отправителя / 00:02 · Сегодня в 17:19   [🔊] [1X] [✕]` + тонкая полоска прогресса снизу.
 */
export const TopVoiceMediaPlayerBar: React.FC<TopVoiceMediaPlayerBarProps> = ({
  isDark,
  senderDisplayName,
  sentTimestampMs,
  currentTimeMs,
  playbackProgress,
  isPlaying,
  playbackRate,
  volume,
  isMuted,
  hasPrevVoice,
  hasNextVoice,
  onTogglePlay,
  onPrevVoice,
  onNextVoice,
  onCyclePlaybackRate,
  onToggleMute,
  onChangeVolume,
  onJumpToMessage,
  onSeekRatio,
  onClosePlayer,
}) => {
  const [volumeHover, setVolumeHover] = useState<boolean>(false);

  const effectiveVol = isMuted ? 0 : volume;
  let speedBtnToneClass = "text-zinc-700 hover:bg-zinc-100";
  if (playbackRate !== 1) {
    speedBtnToneClass = "bg-sky-500/20 text-sky-400";
  } else if (isDark) {
    speedBtnToneClass = "text-zinc-200 hover:bg-white/[0.08]";
  }
  const renderVolumeIcon = () => {
    if (effectiveVol === 0) {
      return <VolumeX className="h-[18px] w-[18px]" />;
    }
    if (effectiveVol < 0.5) {
      return <Volume1 className="h-[18px] w-[18px]" />;
    }
    return <Volume2 className="h-[18px] w-[18px]" />;
  };

  return (
    <motion.div
      key="top-voice-media-player"
      layout
      initial={{ opacity: 0, y: -16, scale: 0.96, filter: "blur(6px)" }}
      animate={{ opacity: 1, y: 0, scale: 1, filter: "blur(0px)" }}
      exit={{ opacity: 0, y: -14, scale: 0.96, filter: "blur(5px)" }}
      transition={{ type: "spring", stiffness: 440, damping: 31, mass: 0.62 }}
      className={cn(
        "pointer-events-auto relative mb-1.5 flex h-[50px] w-full max-w-[740px] items-center justify-between gap-3 overflow-hidden rounded-full border px-3.5 shadow-xl backdrop-blur-2xl",
        isDark
          ? "border-zinc-800/90 bg-[#181820]/96 text-zinc-100"
          : "border-zinc-200/90 bg-white/96 text-zinc-900"
      )}
    >
      {/* Левая группа управления транспортом: [⏪] [⏸/▶] [⏩] */}
      <div className="flex shrink-0 items-center gap-0.5">
        <motion.button
          type="button"
          whileHover={{ scale: 1.08 }}
          whileTap={{ scale: 0.86 }}
          onClick={onPrevVoice}
          disabled={!hasPrevVoice && currentTimeMs < 1500}
          aria-label="Предыдущее голосовое"
          className={cn(
            "flex h-8 w-8 items-center justify-center rounded-full transition-colors cursor-pointer disabled:opacity-35 disabled:cursor-default",
            isDark
              ? "text-zinc-200 hover:bg-white/[0.08]"
              : "text-zinc-700 hover:bg-zinc-100"
          )}
        >
          <Rewind className="h-[17px] w-[17px] fill-current" />
        </motion.button>

        <motion.button
          type="button"
          whileHover={{ scale: 1.08 }}
          whileTap={{ scale: 0.86 }}
          onClick={onTogglePlay}
          aria-label={isPlaying ? "Пауза" : "Воспроизвести"}
          className={cn(
            "relative flex h-9 w-9 items-center justify-center rounded-full transition-colors cursor-pointer",
            isDark
              ? "text-white hover:bg-white/[0.08]"
              : "text-zinc-900 hover:bg-zinc-100"
          )}
        >
          <AnimatePresence mode="popLayout" initial={false}>
            {isPlaying ? (
              <motion.span
                key="top-pause"
                initial={{ opacity: 0, scale: 0.4, rotate: -18, filter: "blur(3px)" }}
                animate={{ opacity: 1, scale: 1, rotate: 0, filter: "blur(0px)" }}
                exit={{ opacity: 0, scale: 0.4, rotate: 18, filter: "blur(3px)" }}
                transition={ICON_MORPH_SPRING}
              >
                <Pause className="h-[19px] w-[19px] fill-current" />
              </motion.span>
            ) : (
              <motion.span
                key="top-play"
                initial={{ opacity: 0, scale: 0.4, rotate: 18, filter: "blur(3px)" }}
                animate={{ opacity: 1, scale: 1, rotate: 0, filter: "blur(0px)" }}
                exit={{ opacity: 0, scale: 0.4, rotate: -18, filter: "blur(3px)" }}
                transition={ICON_MORPH_SPRING}
              >
                <Play className="h-[19px] w-[19px] translate-x-[1px] fill-current" />
              </motion.span>
            )}
          </AnimatePresence>
        </motion.button>

        <motion.button
          type="button"
          whileHover={{ scale: 1.08 }}
          whileTap={{ scale: 0.86 }}
          onClick={onNextVoice}
          disabled={!hasNextVoice}
          aria-label="Следующее голосовое"
          className={cn(
            "flex h-8 w-8 items-center justify-center rounded-full transition-colors cursor-pointer disabled:opacity-35 disabled:cursor-default",
            isDark
              ? "text-zinc-200 hover:bg-white/[0.08]"
              : "text-zinc-700 hover:bg-zinc-100"
          )}
        >
          <FastForward className="h-[17px] w-[17px] fill-current" />
        </motion.button>
      </div>

      {/* Центральный блок: Имя отправителя и `00:02 · Сегодня в 17:19` (клик скроллит к сообщению в ленте) */}
      <button
        type="button"
        onClick={onJumpToMessage}
        className="flex min-w-0 flex-1 flex-col items-start justify-center text-left cursor-pointer"
      >
        <span className="max-w-full truncate text-[14px] font-semibold leading-tight">
          {senderDisplayName}
        </span>
        <span className="max-w-full truncate text-[12px] leading-tight text-zinc-400 tabular-nums">
          {formatTopPlayerElapsed(currentTimeMs)} ·{" "}
          {formatVoiceSentTimestampLabel(sentTimestampMs)}
        </span>
      </button>

      {/* Правая группа управления: [🔊 + ползунок громкости] [1X / 1.5X / 2X] [✕] */}
      <div className="flex shrink-0 items-center gap-1">
        <div
          onMouseEnter={() => setVolumeHover(true)}
          onMouseLeave={() => setVolumeHover(false)}
          className="flex items-center"
        >
          <AnimatePresence initial={false}>
            {volumeHover && (
              <motion.div
                key="vol-slider-wrap"
                initial={{ opacity: 0, width: 0, marginRight: 0 }}
                animate={{ opacity: 1, width: 68, marginRight: 4 }}
                exit={{ opacity: 0, width: 0, marginRight: 0 }}
                transition={{ type: "spring", stiffness: 460, damping: 32 }}
                className="flex items-center overflow-hidden"
              >
                <input
                  type="range"
                  min={0}
                  max={1}
                  step={0.02}
                  value={effectiveVol}
                  onChange={(e) => onChangeVolume(Number(e.target.value))}
                  aria-label="Громкость"
                  className="h-1 w-full accent-sky-400 cursor-pointer"
                />
              </motion.div>
            )}
          </AnimatePresence>

          <motion.button
            type="button"
            whileHover={{ scale: 1.08 }}
            whileTap={{ scale: 0.88 }}
            onClick={onToggleMute}
            aria-label={effectiveVol === 0 ? "Включить звук" : "Выключить звук"}
            className={cn(
              "flex h-8 w-8 items-center justify-center rounded-full transition-colors cursor-pointer",
              isDark
                ? "text-zinc-200 hover:bg-white/[0.08]"
                : "text-zinc-700 hover:bg-zinc-100"
            )}
          >
            {renderVolumeIcon()}
          </motion.button>
        </div>

        {/* Кнопка скорости воспроизведения ТОЛЬКО в верхней капсуле плеера (`1X` / `1.5X` / `2X`) */}
        <motion.button
          type="button"
          whileHover={{ scale: 1.06 }}
          whileTap={{ scale: 0.88 }}
          onClick={onCyclePlaybackRate}
          aria-label="Скорость воспроизведения"
          className={cn(
            "flex h-8 min-w-[36px] items-center justify-center rounded-full px-2 text-[12.5px] font-extrabold tracking-tight tabular-nums transition-colors cursor-pointer",
            speedBtnToneClass
          )}
        >
          {playbackRate}X
        </motion.button>

        <motion.button
          type="button"
          whileHover={{ scale: 1.08 }}
          whileTap={{ scale: 0.88 }}
          onClick={onClosePlayer}
          aria-label="Закрыть плеер"
          className={cn(
            "flex h-8 w-8 items-center justify-center rounded-full transition-colors cursor-pointer",
            isDark
              ? "text-zinc-400 hover:bg-white/[0.08] hover:text-zinc-100"
              : "text-zinc-500 hover:bg-zinc-100 hover:text-zinc-900"
          )}
        >
          <X className="h-[18px] w-[18px]" />
        </motion.button>
      </div>

      {/* Тонкая плавная полоска прогресса вдоль нижнего края верхней капсулы (как на скрине ТГ Web) */}
      <button
        type="button"
        aria-label="Перемотать голосовое сообщение"
        onClick={(e) => {
          const rect = e.currentTarget.getBoundingClientRect();
          if (rect.width > 0) {
            onSeekRatio(
              Math.max(0, Math.min(1, (e.clientX - rect.left) / rect.width))
            );
          }
        }}
        className="absolute inset-x-0 bottom-0 block h-[3px] w-full bg-white/[0.05] p-0 cursor-pointer"
      >
        <span
          style={{
            transform: `scaleX(${Math.max(0, Math.min(1, playbackProgress))})`,
            transformOrigin: "left",
          }}
          className="block h-full w-full bg-sky-400 will-change-transform"
        />
      </button>
    </motion.div>
  );
};

import React, { useEffect, useRef } from "react";
import { cn } from "../../lib/utils";
import {
  LIVE_SAMPLE_INTERVAL_MS,
  quantizeWaveformTo64Bars,
  resampleBytesToBarCount,
  type LiveWaveformSample,
} from "./voiceFormatters";

/**
 * HiDPI `<canvas>` живой вейвформы записи (60/120 FPS):
 * рисует скруглённые антиалиасинговые штрихи (`ctx.lineCap = "round"`) и круглые точки тишины
 * с плавным субпиксельным скольжением справа налево без квадратов и рывков.
 */
export const LiveRecordingWaveformCanvas: React.FC<{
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
                const amp =
                  s.amp < 0.045 ? 0 : Math.min(1, Math.pow(s.amp, 0.78));
                halfH = Math.max(0.12, amp * ease * maxHalfH);
              }
              ctx.moveTo(x, centerY - halfH);
              ctx.lineTo(x, centerY + halfH);
            }
            ctx.stroke();
          } else {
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

/**
 * HiDPI `<canvas>` вейвформы внутри баббла сообщения:
 * плавные антиалиасинговые округлые вертикальные штрихи с 60/120fps заливкой прогресса и скраббингом.
 */
export const BubbleWaveformCanvas: React.FC<{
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

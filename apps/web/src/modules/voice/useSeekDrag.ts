import { useRef, useState } from "react";

const KEY_STEP = 0.05;

/** `isDragging`: человек ещё выбирает место, звучать рано. */
export type SeekHandler = (ratio: number, isDragging: boolean) => void;

/** Перемотка мышью, пальцем и стрелками. Место становится окончательным, когда его отпустили. */
export function useSeekDrag(progress: number, onSeek: SeekHandler) {
  const [dragRatio, setDragRatio] = useState<number | null>(null);
  const dragRatioRef = useRef<number | null>(null);
  const ratio = dragRatio ?? progress;

  const moveTo = (next: number) => {
    const clamped = Math.max(0, Math.min(1, next));
    dragRatioRef.current = clamped;
    setDragRatio(clamped);
    onSeek(clamped, true);
  };

  const release = () => {
    const chosen = dragRatioRef.current;
    if (chosen === null) return;
    dragRatioRef.current = null;
    setDragRatio(null);
    onSeek(chosen, false);
  };

  const moveToPointer = (ev: React.PointerEvent<HTMLElement>) => {
    const rect = ev.currentTarget.getBoundingClientRect();
    if (rect.width > 0) moveTo((ev.clientX - rect.left) / rect.width);
  };

  return {
    ratio,
    isDragging: dragRatio !== null,
    sliderProps: {
      role: "slider",
      tabIndex: 0,
      "aria-valuemin": 0,
      "aria-valuemax": 100,
      "aria-valuenow": Math.round(ratio * 100),
      onKeyDown: (ev: React.KeyboardEvent<HTMLElement>) => {
        if (ev.key !== "ArrowRight" && ev.key !== "ArrowLeft") return;
        ev.preventDefault();
        const from = dragRatioRef.current ?? progress;
        moveTo(from + (ev.key === "ArrowRight" ? KEY_STEP : -KEY_STEP));
      },
      onKeyUp: release,
      onBlur: release,
      onPointerDown: (ev: React.PointerEvent<HTMLElement>) => {
        ev.stopPropagation();
        if (ev.button !== 0) return;
        ev.currentTarget.setPointerCapture(ev.pointerId);
        moveToPointer(ev);
      },
      onPointerMove: (ev: React.PointerEvent<HTMLElement>) => {
        if (ev.currentTarget.hasPointerCapture(ev.pointerId)) moveToPointer(ev);
      },
      // Приходит и когда отпустили, и когда касание прервала система
      onLostPointerCapture: release,
    },
  };
}

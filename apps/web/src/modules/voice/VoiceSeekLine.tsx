import React from "react";
import { cn } from "../../lib/utils";
import { useSeekDrag, type SeekHandler } from "./useSeekDrag";

export interface VoiceSeekLineProps {
  isDark: boolean;
  progress: number;
  onSeek: SeekHandler;
}

/** Полоска перемотки внизу верхнего плеера. Нажимать можно и рядом с ней: область выше самой линии. */
export const VoiceSeekLine: React.FC<VoiceSeekLineProps> = ({ isDark, progress, onSeek }) => {
  const { ratio, isDragging, sliderProps } = useSeekDrag(progress, onSeek);
  const width = `${ratio * 100}%`;

  return (
    <div
      {...sliderProps}
      aria-label="Перемотать голосовое сообщение"
      className="group/seek absolute inset-x-6 -bottom-[3px] flex h-4 cursor-pointer touch-none items-center outline-none"
    >
      <div
        className={cn(
          "h-[3px] w-full overflow-hidden rounded-full transition-[height] group-hover/seek:h-[5px] group-focus-visible/seek:h-[5px]",
          isDark ? "bg-white/15" : "bg-zinc-900/10",
          isDragging && "h-[5px]",
        )}
      >
        <div className="h-full rounded-full bg-sky-400" style={{ width }} />
      </div>
      <div
        className={cn(
          "pointer-events-none absolute h-3 w-3 -translate-x-1/2 rounded-full bg-sky-400 shadow-md transition-transform group-hover/seek:scale-100 group-focus-visible/seek:scale-100",
          isDragging ? "scale-110" : "scale-0",
        )}
        style={{ left: width }}
      />
    </div>
  );
};

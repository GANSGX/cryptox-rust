import React from "react";
import { cn } from "../../lib/utils";

export interface PlayerSliderProps {
  label: string;
  value: number;
  max: number;
  step: number;
  /** Сколько уже загружено, в тех же единицах. */
  loaded?: number;
  valueText?: string;
  className?: string;
  onChange: (value: number) => void;
}

function percent(value: number, max: number): string {
  return `${max > 0 ? Math.min(100, (value / max) * 100) : 0}%`;
}

/** Ползунок плеера, дорожка берёт цвет текста. Сверху лежит невидимый системный, поэтому работают клавиатура и касания. */
export const PlayerSlider: React.FC<PlayerSliderProps> = ({
  label,
  value,
  max,
  step,
  loaded = 0,
  valueText,
  className,
  onChange,
}) => (
  <div className={cn("group/slider relative flex h-5 items-center", className)}>
    <div className="relative h-1 w-full overflow-hidden rounded-full bg-current/25 transition-[height] group-hover/slider:h-1.5">
      <div
        className="absolute inset-y-0 left-0 rounded-full bg-current/30"
        style={{ width: percent(loaded, max) }}
      />
      <div
        className="absolute inset-y-0 left-0 rounded-full bg-sky-400"
        style={{ width: percent(value, max) }}
      />
    </div>
    <div
      className="pointer-events-none absolute h-3 w-3 -translate-x-1/2 rounded-full bg-white shadow-md ring-1 ring-black/10 transition-transform group-hover/slider:scale-125 group-focus-within/slider:scale-125"
      style={{ left: percent(value, max) }}
    />
    <input
      type="range"
      min={0}
      max={max || 1}
      step={step}
      value={value}
      aria-label={label}
      aria-valuetext={valueText}
      onChange={(ev) => onChange(Number(ev.target.value))}
      className="absolute inset-0 m-0 h-full w-full cursor-pointer opacity-0"
    />
  </div>
);

import type { KeyboardEvent, PointerEvent } from "react";
import { useState } from "react";
import type { Series } from "../api";
import { formatClock, formatMoment } from "../format";

const WIDTH = 800;
const HEIGHT = 180;
const TOP = 10;
const STEPS: Record<string, number> = { ArrowLeft: -1, ArrowRight: 1 };

type Point = Series["points"][number];

/** Верх шкалы: круглое число не меньше самой высокой точки. */
export function niceCeiling(value: number): number {
  if (value <= 0) return 1;
  const power = 10 ** Math.floor(Math.log10(value));
  const step = [1, 2, 2.5, 5, 10].find((each) => each * power >= value) ?? 10;
  return step * power;
}

/** Линия рвётся там, где измерений не было. */
function pathOf(points: Point[], x: (idx: number) => number, y: (value: number) => number): string {
  let isDrawing = false;
  let path = "";
  points.forEach(([, value], idx) => {
    if (value === null) {
      isDrawing = false;
      return;
    }
    const isAlone = !isDrawing && (points[idx + 1]?.[1] ?? null) === null;
    path += `${isDrawing ? "L" : "M"}${x(idx).toFixed(1)} ${y(value).toFixed(1)}`;
    // Одинокая точка без длины не видна
    if (isAlone) path += "h0.1";
    isDrawing = true;
  });
  return path;
}

interface LineChartProps {
  title: string;
  points: Point[];
  format: (value: number) => string;
}

/** Одна линия во времени. Точное значение показывают указатель и стрелки. */
export function LineChart({ title, points, format }: LineChartProps) {
  const [chosen, setChosen] = useState<number | null>(null);
  const values = points.flatMap(([, value]) => (value === null ? [] : [value]));
  if (values.length === 0) return <p className="text-sm text-ink-soft">За это время измерений нет.</p>;

  const last = points.length - 1;
  const top = niceCeiling(Math.max(...values));
  const x = (idx: number) => (idx / Math.max(1, last)) * WIDTH;
  const y = (value: number) => HEIGHT - (value / top) * (HEIGHT - TOP);
  const pick = (event: PointerEvent<HTMLElement>) => {
    const box = event.currentTarget.getBoundingClientRect();
    const share = (event.clientX - box.left) / box.width;
    setChosen(Math.round(Math.min(1, Math.max(0, share)) * last));
  };
  const move = (event: KeyboardEvent) => {
    const step = STEPS[event.key];
    if (step === undefined) return;
    event.preventDefault();
    setChosen((now) => Math.min(last, Math.max(0, (now ?? last) + step)));
  };
  const point = chosen === null ? undefined : points[chosen];
  const read = ([at, value]: Point) => `${formatMoment(at)}: ${value === null ? "нет данных" : format(value)}`;
  const [firstAt] = points[0];
  const [lastAt] = points[last];

  return (
    <div>
      <div className="flex gap-2">
        <div className="flex w-14 shrink-0 flex-col justify-between text-right text-xs text-ink-soft tabular-nums">
          <span>{format(top)}</span>
          <span>{format(top / 2)}</span>
          <span>0</span>
        </div>
        <div
          role="slider"
          tabIndex={0}
          aria-label={title}
          aria-valuemin={0}
          aria-valuemax={last}
          aria-valuenow={chosen ?? last}
          aria-valuetext={read(point ?? points[last])}
          className="relative min-w-0 flex-1 touch-pan-y"
          onPointerMove={pick}
          onPointerDown={pick}
          onPointerLeave={() => setChosen(null)}
          onBlur={() => setChosen(null)}
          onKeyDown={move}
        >
          <svg viewBox={`0 0 ${WIDTH} ${HEIGHT}`} preserveAspectRatio="none" className="block h-44 w-full" aria-hidden>
            {[0, top / 2, top].map((value) => (
              <line key={value} x1={0} x2={WIDTH} y1={y(value)} y2={y(value)} className="stroke-line" vectorEffect="non-scaling-stroke" />
            ))}
            <path
              d={pathOf(points, x, y)}
              fill="none"
              className="stroke-series"
              strokeWidth={2}
              strokeLinecap="round"
              strokeLinejoin="round"
              vectorEffect="non-scaling-stroke"
            />
          </svg>
          {point && chosen !== null && (
            <>
              <span className="absolute inset-y-0 w-px bg-ink-soft" style={{ left: `${(chosen / Math.max(1, last)) * 100}%` }} />
              <span
                className="pointer-events-none absolute top-0 rounded-lg border border-line bg-card px-2 py-1 text-xs whitespace-nowrap shadow-lg"
                style={chosen > last / 2 ? { right: `${100 - (chosen / last) * 100 + 1}%` } : { left: `${(chosen / Math.max(1, last)) * 100 + 1}%` }}
              >
                {read(point)}
              </span>
            </>
          )}
        </div>
      </div>
      <div className="mt-1 flex justify-between pl-16 text-xs text-ink-soft">
        <span>{lastAt - firstAt > 86_400_000 ? formatMoment(firstAt) : formatClock(firstAt)}</span>
        <span>сейчас</span>
      </div>
    </div>
  );
}

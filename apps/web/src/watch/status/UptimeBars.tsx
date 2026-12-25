import type { KeyboardEvent } from "react";
import { useState } from "react";
import type { Day } from "../api";
import { formatServerDay, formatSpan } from "../format";

const MINUTE = 60_000;

const measured = (day: Day) => day.works + day.degraded + day.down;

function look(day: Day): string {
  if (measured(day) === 0) return "bg-nothing";
  if (day.down > 0) return "bg-critical";
  return day.degraded > 0 ? "bg-warning" : "bg-good";
}

function describe(day: Day): string {
  if (measured(day) === 0) return "нет данных";
  const parts = [];
  if (day.down > 0) parts.push(`не работало ${formatSpan(day.down * MINUTE)}`);
  if (day.degraded > 0) parts.push(`с перебоями ${formatSpan(day.degraded * MINUTE)}`);
  return parts.length > 0 ? parts.join(", ") : "сбоев не было";
}

const STEPS: Record<string, number> = { ArrowLeft: -1, ArrowRight: 1 };

/** Полоска на каждый день. Подсказка появляется при наведении, касании и от стрелок. */
export function UptimeBars({ days, title }: { days: Day[]; title: string }) {
  const [chosen, setChosen] = useState<number | null>(null);
  const move = (event: KeyboardEvent) => {
    const step = STEPS[event.key];
    if (step === undefined) return;
    event.preventDefault();
    setChosen((last) => Math.min(days.length - 1, Math.max(0, (last ?? days.length - 1) + step)));
  };
  const day = chosen === null ? undefined : days[chosen];
  const now = day ? `${formatServerDay(day.at_ms)}: ${describe(day)}` : "стрелки выбирают день";
  return (
    <div className="relative">
      <div
        role="slider"
        tabIndex={0}
        aria-label={`${title}, 90 дней`}
        aria-valuemin={1}
        aria-valuemax={days.length}
        aria-valuenow={(chosen ?? days.length - 1) + 1}
        aria-valuetext={now}
        className="flex h-9 gap-px sm:gap-0.5"
        onKeyDown={move}
        onBlur={() => setChosen(null)}
        onPointerLeave={() => setChosen(null)}
      >
        {days.map((each, idx) => (
          <span key={each.at_ms} className="flex-1" onPointerEnter={() => setChosen(idx)}>
            <span className={`block h-full rounded-xs ${look(each)} ${idx === chosen ? "scale-y-120" : ""}`} />
          </span>
        ))}
      </div>
      {day && chosen !== null && (
        <div
          className="pointer-events-none absolute bottom-full z-10 mb-2 w-52 rounded-lg border border-line bg-card px-3 py-2 text-xs shadow-lg"
          style={{ left: `clamp(0px, calc(${((chosen + 0.5) / days.length) * 100}% - 6.5rem), calc(100% - 13rem))` }}
        >
          <p className="font-medium">{formatServerDay(day.at_ms)}</p>
          <p className="text-ink-soft">{describe(day)}</p>
        </div>
      )}
    </div>
  );
}

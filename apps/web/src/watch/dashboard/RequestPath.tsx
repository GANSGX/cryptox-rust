import type { RequestStep } from "../api";
import { useLoaded } from "../api";
import { formatMs } from "../format";
import { Answer } from "./Card";
import { outcomeTitle, stepAbout, stepTitle } from "./names";

/** Через какие шаги прошёл запрос и где он провёл время. */
export function RequestPath({ traceId }: { traceId: string }) {
  const loaded = useLoaded<RequestStep[]>(`/api/trace/${traceId}`);
  return (
    <Answer loaded={loaded} empty="Путь этого запроса не сохранился.">
      {(steps) => {
        const total = Math.max(...steps.map((step) => step.after_ms + step.took_ms), 0.001);
        const outcome = outcomeTitle(steps[0].outcome);
        return (
          <>
            {outcome && <p className="mb-3 text-sm">Итог: {outcome}.</p>}
            <ol className="flex flex-col gap-3">
              {steps.map((step) => (
                <li key={`${step.name}-${step.after_ms}-${step.depth}`} style={{ paddingLeft: `${step.depth * 12}px` }}>
                  <div className="flex justify-between gap-3 text-sm">
                    <span>{stepTitle(step.name, step.op)}</span>
                    <span className="tabular-nums">{formatMs(step.took_ms)}</span>
                  </div>
                  <div className="my-1 h-2 rounded-sm bg-soft">
                    <div
                      className="h-2 min-w-0.5 rounded-sm bg-series"
                      style={{ marginLeft: `${(step.after_ms / total) * 100}%`, width: `${(step.took_ms / total) * 100}%` }}
                    />
                  </div>
                  <p className="text-xs text-ink-soft">{stepAbout(step.name)}</p>
                </li>
              ))}
            </ol>
          </>
        );
      }}
    </Answer>
  );
}

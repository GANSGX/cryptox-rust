import type { Incident } from "../api";
import { formatClock, formatMoment, formatSpan } from "../format";
import { StateIcon } from "../StateMark";

const STEPS = { noticed: "Заметили", spread: "Стало хуже", recovered: "Починили" };

function IncidentCard({ incident }: { incident: Incident }) {
  const { started_ms: started, ended_ms: ended } = incident;
  return (
    <article className="rounded-2xl border border-line bg-card p-5">
      <div className="mb-3 flex items-center gap-2">
        <StateIcon state={ended === null ? incident.worst : "works"} />
        <h3 className="font-medium">{formatMoment(started)}</h3>
        <span className="ml-auto text-sm text-ink-soft">
          {ended === null ? "продолжается" : `длился ${formatSpan(ended - started)}`}
        </span>
      </div>
      <ol className="flex flex-col gap-2 text-sm">
        {incident.updates.toReversed().map((update) => (
          <li key={`${update.at_ms}-${update.step}`} className="flex gap-3">
            <time className="w-12 shrink-0 text-ink-soft">{formatClock(update.at_ms)}</time>
            <p>
              <span className="font-medium">{STEPS[update.step]}. </span>
              {update.text}
            </p>
          </li>
        ))}
      </ol>
    </article>
  );
}

export function IncidentList({ incidents }: { incidents: Incident[] }) {
  return (
    <section className="flex flex-col gap-3" aria-label="Сбои">
      <h2 className="text-lg font-semibold">Сбои за 90 дней</h2>
      {incidents.length === 0 && <p className="text-sm text-ink-soft">Не было ни одного.</p>}
      {incidents.map((incident) => (
        <IncidentCard key={incident.started_ms} incident={incident} />
      ))}
    </section>
  );
}

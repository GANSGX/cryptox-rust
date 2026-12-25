import type { PublicStatus, State } from "../api";
import { useLoaded } from "../api";
import { formatClock, formatUptime } from "../format";
import { StateIcon, StateMark } from "../StateMark";
import { IncidentList } from "./IncidentList";
import { UptimeBars } from "./UptimeBars";

const REFRESH_MS = 30_000;

const HEADLINES = {
  works: ["Всё работает", "Сбоев сейчас нет."],
  degraded: ["Есть перебои", "Что-то срабатывает медленно или не с первого раза. Мы это видим и чиним."],
  down: ["Есть сбой", "Часть возможностей сейчас не работает. Мы это видим и чиним."],
  unknown: ["Нет свежих данных", "Проверки сейчас не приходят, поэтому точного ответа нет."],
} as const;

const ORDER: State[] = ["works", "degraded", "down"];

function overall({ services, is_fresh }: PublicStatus): State | null {
  const states = services.map((service) => service.state);
  if (!is_fresh || states.includes(null)) return null;
  return ORDER.findLast((state) => states.includes(state)) ?? null;
}

function Banner({ state, checkedMs }: { state: State | null; checkedMs: number }) {
  const [title, text] = HEADLINES[state ?? "unknown"];
  return (
    <section role="status" className="flex flex-wrap items-center gap-4 rounded-2xl border border-line bg-card p-5">
      <StateIcon state={state} size={36} />
      <div className="min-w-0 flex-1 basis-48">
        <h1 className="text-xl font-semibold">{title}</h1>
        <p className="text-sm text-ink-soft">{text}</p>
      </div>
      {checkedMs > 0 && (
        <span className="text-xs whitespace-nowrap text-ink-soft">проверено в {formatClock(checkedMs)}</span>
      )}
    </section>
  );
}

/** Публичная страница: только то, что важно людям, без внутренних подробностей. */
export function StatusPage() {
  const { data, error } = useLoaded<PublicStatus>("/api/status", REFRESH_MS);
  if (!data) {
    return <p className="p-10 text-center text-ink-soft">{error ? "Страница статуса не отвечает" : "Загрузка…"}</p>;
  }
  // Связь пропала: старым ответам верить нельзя
  const fresh = error ? { ...data, is_fresh: false } : data;
  return (
    <main className="mx-auto flex max-w-3xl flex-col gap-6 px-4 py-10">
      <p className="text-sm font-semibold">CryptoX</p>
      <Banner state={overall(fresh)} checkedMs={data.checked_ms} />
      <section className="divide-y divide-line rounded-2xl border border-line bg-card px-5" aria-label="Сервисы">
        {data.services.map((service) => (
          <article key={service.id} className="py-5" aria-label={service.title}>
            <div className="mb-3 flex items-center justify-between gap-3">
              <h2 className="font-medium">{service.title}</h2>
              <StateMark state={fresh.is_fresh ? service.state : null} />
            </div>
            <UptimeBars days={service.days} title={service.title} />
            <div className="mt-2 flex justify-between text-xs text-ink-soft">
              <span>90 дней назад</span>
              <span>{service.uptime === null ? "ещё нет данных" : `работало ${formatUptime(service.uptime)} времени`}</span>
              <span>сегодня</span>
            </div>
          </article>
        ))}
      </section>
      <IncidentList incidents={data.incidents} />
    </main>
  );
}

import { useState } from "react";
import type { Overview, State } from "../api";
import { useLoaded } from "../api";
import { formatExactClock, formatSpan } from "../format";
import { StateIcon } from "../StateMark";
import { Choice, RowButton } from "./Card";
import { ChecksCard, ErrorsCard, MachineCard, OperationsCard, ServicesCard, SlowCard } from "./Cards";
import type { MeasureId } from "./ChartCard";
import { ChartCard, Tiles } from "./ChartCard";
import type { Opened } from "./Details";
import { Details } from "./Details";
import { JournalCard } from "./JournalCard";

const REFRESH_MS = 5_000;
const PERIODS = [
  [1, "час"],
  [24, "сутки"],
  [168, "неделя"],
] as const;

function verdict({ is_fresh, latest }: Overview): [state: State | null, title: string, text: string] {
  if (!is_fresh) return [null, "Нет свежих проверок", "Наблюдение запущено недавно или зависло. Подождите полминуты."];
  const { problems } = latest;
  if (problems.length === 0) return ["works", "Всё работает", "Ничего делать не нужно."];
  if (problems.some((problem) => problem.severity === "critical")) {
    return ["down", "Нужна помощь", "Люди это уже замечают. Ниже написано, что делать."];
  }
  return ["degraded", "Есть на что посмотреть", "Людям сейчас не мешает, но лучше не откладывать."];
}

function Header({ overview }: { overview: Overview }) {
  const [state, title, text] = verdict(overview);
  const { numbers, checked_ms: checkedMs } = overview.latest;
  return (
    <section role="status" className="flex flex-wrap items-center gap-4 rounded-2xl border border-line bg-card p-4">
      <StateIcon state={state} size={32} />
      <div className="min-w-0 flex-1 basis-60">
        <h1 className="text-lg font-semibold">{title}</h1>
        <p className="text-sm text-ink-soft">{text}</p>
      </div>
      <p className="text-xs text-ink-soft sm:text-right">
        {numbers.uptime_ms !== null && <span className="block">без остановок {formatSpan(numbers.uptime_ms)}</span>}
        {checkedMs > 0 && <span className="block">проверено в {formatExactClock(checkedMs)}</span>}
        <span className="block">{overview.telegram ? "Telegram подключён" : "Telegram не подключён"}</span>
      </p>
    </section>
  );
}

/** Всё наблюдение в одном окне. Любая строка открывает подробности здесь же. */
export function DashboardPage() {
  const { data: overview, error } = useLoaded<Overview>("/api/overview", REFRESH_MS);
  const [hours, setHours] = useState<number>(24);
  const [measure, setMeasure] = useState<MeasureId>("latency");
  const [opened, setOpened] = useState<Opened | null>(null);
  if (!overview) return <p className="p-10 text-center text-ink-soft">{error ?? "Загрузка…"}</p>;

  const { problems, numbers } = overview.latest;
  const now = Date.now();
  return (
    <main className="mx-auto flex max-w-6xl flex-col gap-3 px-4 py-6">
      <div className="flex items-center justify-between">
        <p className="text-sm font-semibold">CryptoX</p>
        <Choice label="Период" options={PERIODS} value={hours} onChange={setHours} />
      </div>
      <Header overview={error ? { ...overview, is_fresh: false } : overview} />
      {problems.length > 0 && (
        <section aria-label="Что не так" className="rounded-2xl border border-line bg-card px-4 py-2">
          {problems.map((problem) => (
            <RowButton key={problem.id} onClick={() => setOpened({ kind: "problem", problem })}>
              <StateIcon state={problem.severity === "critical" ? "down" : "degraded"} />
              <span className="min-w-0 flex-1">
                <span className="block font-medium">{problem.title}</span>
                <span className="block text-xs text-ink-soft">{problem.what}</span>
              </span>
            </RowButton>
          ))}
        </section>
      )}
      <Tiles numbers={numbers} chosen={measure} onChoose={setMeasure} />
      <ChartCard id={measure} hours={hours} />
      <div className="grid gap-3 md:grid-cols-2 lg:grid-cols-3">
        <ServicesCard overview={overview} onOpen={(service) => setOpened({ kind: "service", service })} />
        <ErrorsCard hours={hours} onOpen={(each) => setOpened({ kind: "error", error: each })} />
        <SlowCard hours={hours} onOpen={(request) => setOpened({ kind: "request", request })} />
        <OperationsCard hours={hours} />
        <MachineCard overview={overview} now={now} />
        <ChecksCard checks={overview.checks} now={now} />
      </div>
      <JournalCard hours={hours} onOpen={(line) => setOpened({ kind: "line", line })} />
      {opened && <Details opened={opened} overview={overview} onOpen={setOpened} onClose={() => setOpened(null)} />}
    </main>
  );
}

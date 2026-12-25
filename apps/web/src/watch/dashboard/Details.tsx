import { X } from "lucide-react";
import type { ReactNode } from "react";
import { useEffect, useRef } from "react";
import type { Advice, FoundRequest, JournalLine, Overview, Problem, RepeatedError, ServiceId } from "../api";
import { useLoaded } from "../api";
import { formatMoment, formatMs, plural } from "../format";
import { StateMark } from "../StateMark";
import { Answer, RowButton } from "./Card";
import { operationTitle, serviceOf } from "./names";
import { RequestPath } from "./RequestPath";

export type Opened =
  | { kind: "problem"; problem: Problem }
  | { kind: "service"; service: ServiceId }
  | { kind: "error"; error: RepeatedError }
  | { kind: "line"; line: JournalLine }
  | { kind: "request"; request: FoundRequest };

function AdviceText({ advice }: { advice: Advice }) {
  const parts = [
    ["Что это значит", advice.what],
    ["Почему бывает", advice.why],
    ["Что делать", advice.action],
  ];
  return (
    <dl className="flex flex-col gap-3 text-sm">
      {parts.map(([title, text]) => (
        <div key={title}>
          <dt className="text-xs text-ink-soft">{title}</dt>
          <dd>{text}</dd>
        </div>
      ))}
    </dl>
  );
}

function Section({ title, children }: { title: string; children: ReactNode }) {
  return (
    <section className="border-t border-line pt-4">
      <h3 className="mb-2 text-sm font-semibold">{title}</h3>
      {children}
    </section>
  );
}

interface SourceProps {
  place: string;
  details: string;
  traceId: string;
}

/** Где это в коде и как шёл запрос. */
function Source({ place, details, traceId }: SourceProps) {
  return (
    <>
      <Section title="Подробности">
        {details && <p className="mb-1 text-sm break-words">{details}</p>}
        <p className="font-mono text-xs break-all text-ink-soft">{place || "место в коде неизвестно"}</p>
      </Section>
      {traceId && (
        <Section title="Путь запроса">
          <RequestPath traceId={traceId} />
        </Section>
      )}
    </>
  );
}

function ServiceDetails({ service, overview, onOpen }: { service: ServiceId; overview: Overview; onOpen: (next: Opened) => void }) {
  const loaded = useLoaded<FoundRequest[]>("/api/traces?hours=24");
  const own = loaded.data && loaded.data.filter((request) => serviceOf(request.op) === service).slice(0, 10);
  const problems = overview.latest.problems.filter((problem) => problem.service === service);
  const state = overview.latest.services.find(([id]) => id === service)?.[1] ?? null;
  return (
    <>
      <StateMark state={overview.is_fresh ? state : null} />
      {problems.map((problem) => (
        <Section key={problem.id} title={problem.title}>
          <AdviceText advice={problem} />
        </Section>
      ))}
      {problems.length === 0 && <p className="text-sm">Сейчас всё в порядке, делать ничего не нужно.</p>}
      {service !== "app" && (
        <Section title="Самые долгие запросы за сутки">
          <Answer loaded={{ ...loaded, data: own }} empty="Запросов не было.">
            {(requests) =>
              requests.map((request) => (
                <RowButton key={request.trace_id} onClick={() => onOpen({ kind: "request", request })}>
                  <span className="flex-1">{operationTitle(request.op)}</span>
                  <span className="tabular-nums">{formatMs(request.took_ms)}</span>
                </RowButton>
              ))
            }
          </Answer>
        </Section>
      )}
    </>
  );
}

function titleOf(opened: Opened, overview: Overview): string {
  switch (opened.kind) {
    case "problem":
      return opened.problem.title;
    case "service":
      return new Map(overview.titles).get(opened.service) ?? opened.service;
    case "error":
      return opened.error.text;
    case "line":
      return opened.line.text;
    case "request":
      return operationTitle(opened.request.op);
  }
}

function Content({ opened, overview, onOpen }: Omit<DetailsProps, "onClose">) {
  switch (opened.kind) {
    case "problem":
      return <AdviceText advice={opened.problem} />;
    case "service":
      return <ServiceDetails service={opened.service} overview={overview} onOpen={onOpen} />;
    case "error": {
      const { error } = opened;
      return (
        <>
          <p className="text-sm text-ink-soft">
            {plural(error.count, "раз", "раза", "раз")}, впервые {formatMoment(error.first_ms)}, последний{" "}
            {formatMoment(error.last_ms)}
          </p>
          <AdviceText advice={error.advice} />
          <Source place={error.place} details={error.details} traceId={error.trace_id} />
        </>
      );
    }
    case "line": {
      const { line } = opened;
      return (
        <>
          <p className="text-sm text-ink-soft">{formatMoment(line.at_ms)}</p>
          <Source place={line.place} details={line.details} traceId={line.trace_id} />
        </>
      );
    }
    case "request":
      return (
        <>
          <p className="text-sm text-ink-soft">
            {formatMoment(opened.request.started_ms)}, занял {formatMs(opened.request.took_ms)}
          </p>
          <RequestPath traceId={opened.request.trace_id} />
        </>
      );
  }
}

interface DetailsProps {
  opened: Opened;
  overview: Overview;
  onOpen: (next: Opened) => void;
  onClose: () => void;
}

/** Всё о выбранном, не уходя с дашборда. */
export function Details({ opened, overview, onOpen, onClose }: DetailsProps) {
  const dialog = useRef<HTMLDialogElement>(null);
  useEffect(() => dialog.current?.showModal(), []);
  const title = titleOf(opened, overview);
  return (
    <dialog
      ref={dialog}
      aria-label={title}
      className="m-0 ml-auto h-dvh max-h-none w-full max-w-md overflow-y-auto border-l border-line bg-card p-5 text-ink backdrop:bg-black/40"
      onClose={onClose}
    >
      <div className="mb-4 flex items-start gap-3">
        <h2 className="min-w-0 flex-1 text-lg font-semibold break-words">{title}</h2>
        <button type="button" aria-label="Закрыть" className="rounded-lg p-1 hover:bg-soft" onClick={() => dialog.current?.close()}>
          <X size={20} aria-hidden />
        </button>
      </div>
      <div className="flex flex-col gap-4">
        <Content opened={opened} overview={overview} onOpen={onOpen} />
      </div>
    </dialog>
  );
}

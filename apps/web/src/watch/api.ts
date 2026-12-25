import { useEffect, useState } from "react";

export type ServiceId = "app" | "messages" | "sign_in" | "files";
export type State = "works" | "degraded" | "down";

export interface Day {
  at_ms: number;
  works: number;
  degraded: number;
  down: number;
}

export interface Incident {
  started_ms: number;
  ended_ms: number | null;
  worst: State;
  services: ServiceId[];
  updates: { at_ms: number; step: "noticed" | "spread" | "recovered"; text: string }[];
}

export interface PublicStatus {
  checked_ms: number;
  is_fresh: boolean;
  services: { id: ServiceId; title: string; state: State | null; uptime: number | null; days: Day[] }[];
  incidents: Incident[];
}

export interface Advice {
  what: string;
  why: string;
  action: string;
}

export interface Problem extends Advice {
  id: string;
  severity: "warning" | "critical";
  title: string;
  service: ServiceId | null;
}

export interface Checks {
  at_ms: number;
  steps: { title: string; is_ok: boolean; tests: number | null; coverage: number | null }[];
}

export interface Overview {
  is_fresh: boolean;
  latest: {
    checked_ms: number;
    services: [ServiceId, State][];
    problems: Problem[];
    numbers: {
      online: number | null;
      accounts: number | null;
      messages_per_minute: number | null;
      latency_ms: number | null;
      failed_percent: number | null;
      uptime_ms: number | null;
      last_backup_ms: number | null;
    };
    load: { cpu_percent: number; memory_percent: number; disk_percent: number; disk_free_bytes: number };
  };
  titles: [ServiceId, string][];
  checks: Checks | null;
  telegram: boolean;
}

export interface JournalLine {
  at_ms: number;
  level: string;
  text: string;
  details: string;
  place: string;
  trace_id: string;
}

export interface RepeatedError {
  text: string;
  place: string;
  details: string;
  level: string;
  count: number;
  first_ms: number;
  last_ms: number;
  trace_id: string;
  is_new: boolean;
  advice: Advice;
}

export interface Series {
  name: string;
  points: [number, number | null][];
}

export interface FoundRequest {
  trace_id: string;
  op: string;
  started_ms: number;
  took_ms: number;
}

export interface RequestStep {
  name: string;
  op: string;
  outcome: string;
  after_ms: number;
  took_ms: number;
  depth: number;
}

async function load<T>(url: string, signal: AbortSignal): Promise<T> {
  const reply = await fetch(url, { signal });
  const body = (await reply.json().catch(() => ({}))) as T & { error?: string };
  if (!reply.ok) throw new Error(body.error ?? `ответ ${reply.status}`);
  return body;
}

export interface Loaded<T> {
  data: T | null;
  error: string | null;
}

const NOTHING = { data: null, error: null };

/** Загружает и обновляет данные. При обрыве связи показывает последние, но говорит об ошибке. */
export function useLoaded<T>(url: string, everyMs: number | null = null): Loaded<T> {
  const [loaded, setLoaded] = useState<Loaded<T> & { url: string }>({ ...NOTHING, url });
  useEffect(() => {
    const stop = new AbortController();
    const refresh = () =>
      load<T>(url, stop.signal).then(
        (data) => setLoaded({ data, error: null, url }),
        (err: unknown) => {
          if (stop.signal.aborted) return;
          const error = err instanceof TypeError ? "Нет связи с наблюдением" : (err as Error).message;
          setLoaded((last) => ({ data: last.url === url ? last.data : null, error, url }));
        },
      );
    void refresh();
    const timer = everyMs === null ? undefined : setInterval(() => void refresh(), everyMs);
    return () => {
      stop.abort();
      clearInterval(timer);
    };
  }, [url, everyMs]);
  // Ответ на прошлый вопрос не должен мелькнуть под новым
  return loaded.url === url ? loaded : NOTHING;
}

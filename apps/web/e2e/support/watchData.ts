import type { Page } from "@playwright/test";
import type {
  FoundRequest,
  JournalLine,
  Overview,
  PublicStatus,
  RepeatedError,
  RequestStep,
  Series,
} from "../../src/watch/api";

const MINUTE = 60_000;
const HOUR = 60 * MINUTE;
const DAY = 24 * HOUR;
const TRACE = "815bf224c584d8141906545bbdc4cdda";

const advice = {
  what: "Сервер не смог сохранить данные.",
  why: "Кончилось место или диск сломан.",
  action: "Проверьте свободное место.",
};

/** Ответы программы наблюдения на момент сбоя. Вид ответов проверяют её собственные тесты. */
export function troubled(now = Date.now()) {
  const today = Math.floor(now / DAY) * DAY;
  const days = Array.from({ length: 90 }, (_, idx) => ({
    at_ms: today - (89 - idx) * DAY,
    works: idx < 10 ? 0 : 1_440,
    degraded: 0,
    down: 0,
  }));
  const broken = days.map((day, idx) => (idx === 88 ? { ...day, works: 1_300, degraded: 75, down: 65 } : day));
  const status: PublicStatus = {
    checked_ms: now,
    is_fresh: true,
    services: [
      { id: "app", title: "Приложение", state: "works", uptime: 100, days },
      { id: "messages", title: "Сообщения", state: "works", uptime: 99.999, days },
      { id: "sign_in", title: "Вход и регистрация", state: "works", uptime: null, days },
      { id: "files", title: "Фото, видео и файлы", state: "down", uptime: 99.5, days: broken },
    ],
    incidents: [
      {
        started_ms: now - 5 * MINUTE,
        ended_ms: null,
        worst: "down",
        services: ["files"],
        updates: [{ at_ms: now - 5 * MINUTE, step: "noticed", text: "Фото, видео и файлы не загружаются." }],
      },
      {
        started_ms: now - 2 * DAY,
        ended_ms: now - 2 * DAY + 130 * MINUTE,
        worst: "degraded",
        services: ["messages"],
        updates: [
          { at_ms: now - 2 * DAY, step: "noticed", text: "Сообщения отправляются с задержкой." },
          { at_ms: now - 2 * DAY + 130 * MINUTE, step: "recovered", text: "Всё снова работает." },
        ],
      },
    ],
  };
  const overview: Overview = {
    is_fresh: true,
    latest: {
      checked_ms: now,
      services: status.services.map(({ id, state }) => [id, state ?? "works"]),
      problems: [
        { id: "service:Files", severity: "critical", title: "Фото, видео и файлы: сбоев 4 из 4", service: "files", ...advice },
        { id: "backup", severity: "warning", title: "Резервных копий нет", service: null, ...advice },
      ],
      numbers: {
        online: 1_284,
        accounts: 5_000,
        messages_per_minute: 3_910,
        latency_ms: 18.2,
        failed_percent: 0.02,
        uptime_ms: 6 * DAY + 4 * HOUR,
        last_backup_ms: now - 5 * HOUR,
      },
      load: { cpu_percent: 23, memory_percent: 41, disk_percent: 58, disk_free_bytes: 200 * 1024 ** 3 },
    },
    titles: status.services.map(({ id, title }) => [id, title]),
    checks: {
      at_ms: now - 2 * HOUR,
      steps: [
        { title: "сервер", is_ok: true, tests: 201, coverage: 95.4 },
        { title: "стиль и типы", is_ok: false, tests: null, coverage: null },
      ],
    },
    telegram: true,
  };
  const errors: RepeatedError[] = [
    {
      text: "ошибка записи на диск",
      place: "services/edge-gateway/src/state/history_store.rs:13",
      details: "нет места",
      level: "error",
      count: 4,
      first_ms: now - 5 * MINUTE,
      last_ms: now - MINUTE,
      trace_id: TRACE,
      is_new: true,
      advice,
    },
    {
      text: "сводка чата не построена",
      place: "services/edge-gateway/src/ops/directory.rs:112",
      details: "",
      level: "warn",
      count: 1,
      first_ms: now - 5 * HOUR,
      last_ms: now - 5 * HOUR,
      trace_id: "",
      is_new: false,
      advice,
    },
  ];
  const journal: JournalLine[] = Array.from({ length: 130 }, (_, idx) => ({
    at_ms: now - idx * MINUTE,
    level: idx === 0 ? "error" : "info",
    text: idx === 0 ? "ошибка записи на диск" : `событие ${idx}`,
    details: idx === 0 ? "нет места" : "",
    place: idx === 0 ? "src/state/history_store.rs:13" : "",
    trace_id: idx === 0 ? TRACE : "",
  }));
  const requests: FoundRequest[] = [
    { trace_id: TRACE, op: "media_upload", started_ms: now - MINUTE, took_ms: 1_240 },
    { trace_id: "cd34", op: "message_send", started_ms: now - HOUR, took_ms: 12.4 },
  ];
  const steps: RequestStep[] = [
    { name: "operation", op: "media_upload", outcome: "failed", after_ms: 0, took_ms: 1_240, depth: 0 },
    { name: "wait_for_thread", op: "", outcome: "", after_ms: 0.1, took_ms: 0.2, depth: 1 },
    { name: "work", op: "", outcome: "", after_ms: 0.4, took_ms: 1_239, depth: 1 },
    { name: "disk_write", op: "", outcome: "", after_ms: 12, took_ms: 1_200, depth: 2 },
  ];
  const wave = (idx: number) => (idx === 100 ? 62.5 : 18 + 4 * Math.sin(idx / 9) + 2 * Math.sin(idx / 2.3));
  const points = Array.from({ length: 241 }, (_, idx): [number, number | null] => [
    now - (240 - idx) * 6 * MINUTE,
    idx > 150 && idx < 160 ? null : wave(idx),
  ]);
  const operations: Series[] = [
    { name: "message_send", points: [[now, 12]] },
    { name: "media_upload", points: [[now - MINUTE, 1_100], [now, null]] },
  ];
  return { status, overview, errors, journal, requests, steps, points, operations };
}

export type WatchData = ReturnType<typeof troubled>;

/** Подменяет ответы наблюдения и запоминает, о чём его спросили. */
export async function serveWatch(page: Page, data: WatchData): Promise<URL[]> {
  const asked: URL[] = [];
  const answers: [string, (url: URL) => unknown][] = [
    ["status", () => data.status],
    ["overview", () => data.overview],
    ["errors", () => data.errors],
    ["journal", (url) => data.journal.filter((line) => line.text.includes(url.searchParams.get("text") ?? ""))],
    ["traces", () => data.requests],
    ["trace/", () => data.steps],
    ["chart/operations", () => data.operations],
    ["chart/", () => [{ name: "", points: data.points }]],
  ];
  await page.route(/\/api\//, (route) => {
    const url = new URL(route.request().url());
    asked.push(url);
    const found = answers.find(([name]) => url.pathname.startsWith(`/api/${name}`));
    return route.fulfill({ json: found?.[1](url) });
  });
  return asked;
}

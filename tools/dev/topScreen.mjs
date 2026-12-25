// Рисует экран just top: одна строка текста на каждую строку терминала.
import { color } from "./screen.mjs";

const clock = new Intl.DateTimeFormat("ru-RU", { timeStyle: "medium" });
const number = new Intl.NumberFormat("ru-RU", { maximumFractionDigits: 1 });
const LEVELS = {
  error: ["ошибка", color.bad],
  warn: ["внимание", color.warning],
  info: ["событие", color.good],
};

/** Строка журнала не должна управлять терминалом: стирать экран или подменять соседние строки. */
const harmless = (text) => text.replaceAll(/\p{Cc}/gu, " ");

const strip = (text) => text.replaceAll(/\x1b\[[\d;]*m/g, "");

/** Обрезает по видимой длине: коды цвета места не занимают. */
export function fit(text, width) {
  if (strip(text).length <= width) return text;
  let shown = 0;
  let result = "";
  for (const [part] of text.matchAll(/\x1b\[[\d;]*m|[^]/gu)) {
    if (part.startsWith("\x1b[")) result += part;
    else if (shown < width - 1) {
      result += part;
      shown += 1;
    }
  }
  return `${result}…`;
}

function bar(share, width) {
  const filled = Math.round(Math.min(1, Math.max(0, share)) * width);
  return color.accent("█".repeat(filled)) + color.dim("░".repeat(width - filled));
}

function duration(ms) {
  const minutes = Math.floor(ms / 60_000);
  const [days, hours] = [Math.floor(minutes / 1_440), Math.floor((minutes % 1_440) / 60)];
  if (days > 0) return `${days} д ${hours} ч`;
  return hours > 0 ? `${hours} ч ${minutes % 60} мин` : `${minutes} мин`;
}

function verdict({ is_fresh: isFresh, latest }) {
  if (!isFresh) return color.warning("● нет свежих проверок");
  if (latest.problems.length === 0) return color.good("● всё работает");
  const isCritical = latest.problems.some((problem) => problem.severity === "critical");
  return isCritical ? color.bad("● нужна помощь") : color.warning("● есть на что посмотреть");
}

/** Числа показываются рядом с наибольшим за время просмотра, скорость с целью в 50 мс. */
function gauges({ numbers, load }, peaks, width) {
  const track = (name, value) => (peaks[name] = Math.max(peaks[name] ?? 1, value ?? 0));
  const show = (value, unit = "") => (value === null ? "нет данных" : `${number.format(value)}${unit}`);
  const rows = [
    ["в сети", (numbers.online ?? 0) / track("online", numbers.online), show(numbers.online)],
    [
      "сообщений/мин",
      (numbers.messages_per_minute ?? 0) / track("messages", numbers.messages_per_minute),
      show(numbers.messages_per_minute),
    ],
    ["ответ", (numbers.latency_ms ?? 0) / 50, show(numbers.latency_ms, " мс")],
    ["диск", load.disk_percent / 100, show(Math.round(load.disk_percent), "%")],
  ];
  const barWidth = Math.max(10, width - 32);
  return rows.map(([title, share, value]) => `${color.dim(title.padEnd(15))}${bar(share, barWidth)} ${value.padStart(12)}`);
}

function journalRow({ at_ms: at, level, text, details, place }) {
  const [label, paint] = LEVELS[level] ?? [level, color.dim];
  const why = details ? `: ${details}` : "";
  const where = level === "info" ? "" : `  ${color.accent(place)}`;
  return `${color.dim(clock.format(at))} ${paint(label.padEnd(8))} ${harmless(text + why)}${where}`;
}

/**
 * @param view то, что ответил дашборд, и то, что выбрал человек:
 *   { overview, lines, journalError, onlyErrors, search, isTyping, peaks }
 */
export function render(view, width, height) {
  const { overview, lines, journalError, onlyErrors, search, isTyping, peaks } = view;
  const { latest } = overview;
  const rule = color.dim("─".repeat(width));
  const title = `${color.bold("CryptoX")} ${verdict(overview)}`;
  const uptime = latest.numbers.uptime_ms === null ? "" : `работает ${duration(latest.numbers.uptime_ms)}`;
  const gap = " ".repeat(Math.max(1, width - strip(title).length - uptime.length));
  const problems = latest.problems.flatMap((problem) => [
    `${problem.severity === "critical" ? color.bad("✗") : color.warning("!")} ${problem.title}`,
    color.dim(`  ${problem.action}`),
  ]);
  const head = [title + gap + color.dim(uptime), "", ...gauges(latest, peaks, width), rule, ...problems];
  if (problems.length > 0) head.push(rule);

  const find = isTyping || search ? `поиск: ${search}${isTyping ? "▏" : ""}` : "/ поиск";
  const foot = [rule, color.dim(`q выход   e ${onlyErrors ? "показать всё" : "только ошибки"}   ${find}`)];
  const room = Math.max(1, height - head.length - foot.length);
  const empty = journalError ?? "записей нет";
  const journal = lines.length > 0 ? lines.slice(0, room).reverse().map(journalRow) : [color.dim(empty)];
  const padding = Array(Math.max(0, room - journal.length)).fill("");
  return [...head, ...journal, ...padding, ...foot].map((line) => fit(line, width));
}

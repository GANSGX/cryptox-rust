import { expect, test } from "vitest";
import { fit, render } from "../../../tools/dev/topScreen.mjs";
import { niceCeiling } from "../src/watch/dashboard/LineChart";
import { operationTitle, outcomeTitle, serviceOf, stepTitle } from "../src/watch/dashboard/names";
import { formatAgo, formatMs, formatSpan, formatUptime, plural } from "../src/watch/format";

const MINUTE = 60_000;
const spaces = (text) => text.replaceAll(/\s/g, " ");

test("промежутки и числа читаются по-русски", () => {
  expect(formatSpan(30_000)).toBe("меньше минуты");
  expect(formatSpan(65 * MINUTE)).toBe("1 ч 5 мин");
  expect(formatSpan(120 * MINUTE)).toBe("2 ч");
  expect(formatSpan((6 * 1_440 + 5) * MINUTE)).toBe("6 д");
  expect(formatAgo(0, 1_000)).toBe("только что");
  expect(formatAgo(0, 5 * MINUTE)).toBe("5 мин назад");
  expect(spaces(formatMs(1_240))).toBe("1,24 с");
  expect(spaces(formatMs(0.284))).toBe("0,28 мс");
  expect([1, 2, 5, 11, 12, 21, 104].map((n) => plural(n, "раз", "раза", "раз"))).toEqual([
    "1 раз", "2 раза", "5 раз", "11 раз", "12 раз", "21 раз", "104 раза",
  ]);
});

test("после сбоя доступность не округляется до ста", () => {
  expect(formatUptime(99.9999)).toBe("99,99%");
  expect(formatUptime(100)).toBe("100%");
});

test("верх графика круглый и не ниже самой высокой точки", () => {
  expect([0, 0.3, 1, 18, 21, 62.5, 730].map(niceCeiling)).toEqual([1, 0.5, 1, 20, 25, 100, 1_000]);
});

test("незнакомая операция не ломает дашборд", () => {
  expect(operationTitle("something_new")).toBe("something_new");
  expect(serviceOf("something_new")).toBe("messages");
  expect(stepTitle("something_new", "")).toBe("something_new");
  expect(outcomeTitle("")).toBe("");
});

const overview = (problems = []) => ({
  is_fresh: true,
  latest: {
    problems,
    numbers: { online: 3, messages_per_minute: null, latency_ms: 18.24, uptime_ms: 100 * MINUTE },
    load: { disk_percent: 58 },
  },
});
const view = (changes) => ({
  overview: overview(), lines: [], journalError: null, onlyErrors: false, search: "", isTyping: false, peaks: {}, ...changes,
});
const plain = (lines) => lines.map((line) => spaces(line.replaceAll(/\x1b\[\d+m/g, "")));

test("экран just top заполняет терминал ровно и ничего не переносит", () => {
  const long = { at_ms: 0, level: "error", text: "очень длинная ошибка ".repeat(20), details: "", place: "a.rs:1" };
  const lines = plain(render(view({ lines: Array(50).fill(long) }), 80, 24));
  expect(lines).toHaveLength(24);
  expect(Math.max(...lines.map((line) => line.length))).toBe(80);
  expect(lines[0]).toMatch(/^CryptoX ● всё работает.*работает 1 ч 40 мин$/);
  expect(lines.join("\n")).toMatch(/ответ .*18,2 мс/);
  expect(lines.join("\n")).toMatch(/сообщений\/мин .*нет данных/);
});

test("запись журнала не может управлять терминалом", () => {
  const line = { at_ms: 0, level: "info", text: "вход\x1b[2J\nвсё хорошо", details: "\x07", place: "" };
  const text = render(view({ lines: [line] }), 100, 24).join("");
  expect(text).toContain("вход [2J всё хорошо:  ");
  expect(text).not.toContain("\x1b[2J");
});

test("just top показывает беду, что делать, и почему журнал пуст", () => {
  const problem = { severity: "critical", title: "Диск занят", action: "Освободите место." };
  const text = plain(render(view({
    overview: overview([problem]), journalError: "Журнал: нет связи", isTyping: true, search: "диск", onlyErrors: true,
  }), 80, 24)).join("\n");
  for (const part of ["● нужна помощь", "✗ Диск занят", "Освободите место.", "Журнал: нет связи", "поиск: диск▏", "e показать всё"]) {
    expect(text).toContain(part);
  }
});

test("обрезанная строка сохраняет цвет и не рвёт его коды", () => {
  expect(fit("\x1b[31mошибка\x1b[0m", 4)).toBe("\x1b[31mоши\x1b[0m…");
  expect(fit("\x1b[31mоши\x1b[0m", 4)).toBe("\x1b[31mоши\x1b[0m");
});

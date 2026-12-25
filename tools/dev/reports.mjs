// Разбирает вывод cargo, Vitest и Playwright. Читает его по строкам: вывод бывает в мегабайты.
import path from "node:path";

export const REQUIRED_PERCENT = 95;

const wordsOf = (line) => line.split(" ").filter(Boolean);
const linesOf = (output) => output.split("\n").map((line) => line.trim());

/** Число прямо перед словом: «244 tests run» и «tests» дают 244. */
function countBefore(line, word) {
  const words = wordsOf(line);
  const count = Number(words[words.indexOf(word) - 1]);
  return Number.isNaN(count) ? undefined : count;
}

/** Строки таблицы cargo-llvm-cov: имя, затем по три числа для участков, функций и строк кода. */
const tableRow = (line) => {
  const [name, ...cells] = wordsOf(line);
  return { name, missed: Number(cells[7]), percent: Number.parseFloat(cells[8]) };
};

export function serverCoverage(output) {
  const total = linesOf(output).find((line) => line.startsWith("TOTAL "));
  return total && tableRow(total).percent;
}

export function webCoverage(output) {
  const label = "Покрытие приложения: ";
  const line = linesOf(output).find((text) => text.startsWith(label));
  return line && Number.parseFloat(line.slice(label.length));
}

export function serverTests(output) {
  const line = linesOf(output).find((text) => text.includes(" tests run"));
  return line && countBefore(line, "tests");
}

export function unitTests(output) {
  const line = linesOf(output).find((text) => text.startsWith("Tests "));
  return line && countBefore(line, "passed");
}

export function scenarios(output) {
  const line = linesOf(output).find((text) => wordsOf(text)[1] === "passed" && text.endsWith(")"));
  return line && countBefore(line, "passed");
}

/** Все тесты прошли, но проверено меньше нужного: где тестов не хватает сильнее всего. */
function shortfall(lines, percent) {
  const files = lines
    .filter((line) => wordsOf(line)[0]?.endsWith(".rs"))
    .map(tableRow)
    .filter(({ missed }) => missed > 0)
    .sort((a, b) => b.missed - a.missed)
    .slice(0, 5);
  const details = files.map(({ name, missed }) => `${String(missed).padStart(4)} строк без проверки  ${name}`);
  return [{ title: `проверено ${percent}% кода, а нужно ${REQUIRED_PERCENT}%`, details: details.join("\n") }];
}

const SERVER_FAILURES = ["FAIL", "TIMEOUT", "SIGABRT"];

/** Упавшие тесты сервера: имя, что случилось, где и как повторить. */
export function serverFailures(output) {
  const lines = linesOf(output);
  const failed = lines.filter((line) => SERVER_FAILURES.some((state) => line.startsWith(`${state} [`)));
  if (failed.length === 0) {
    const percent = serverCoverage(output);
    return percent < REQUIRED_PERCENT ? shortfall(lines, percent) : [];
  }
  return [...new Set(failed.map((line) => wordsOf(line).slice(-2).join(" ")))].map((title) => {
    const name = title.split(" ").at(-1);
    const at = lines.findIndex((line) => line.startsWith(`thread '${name}'`) && line.includes(" panicked at "));
    const reason = at < 0 ? [] : lines.slice(at + 1);
    const end = reason.findIndex((line) => line === "" || line.startsWith("note:"));
    return {
      title,
      details: reason.slice(0, end < 0 ? undefined : end).join("\n"),
      place: at < 0 ? "" : lines[at].split(" panicked at ")[1].replace(/:$/, ""),
      retry: `just test ${name}`,
    };
  });
}

function unitFailure(lines, at) {
  const [file, ...title] = lines[at].slice("FAIL".length).trim().split(" > ");
  const pointer = lines.slice(at).find((line) => line.startsWith("❯ ")) ?? "";
  return {
    title: title.join(" > "),
    details: lines[at + 1] ?? "",
    place: pointer && `apps/web/${wordsOf(pointer).at(-1)}`,
    retry: `cd apps/web; node node_modules/vitest/vitest.mjs run ${file}`,
  };
}

function scenarioFailure(lines, at) {
  const [, where, ...title] = lines[at].split(" › ");
  const [file, line] = where.split(":");
  return {
    title: title.join(" › ").replaceAll("─", "").trim(),
    details: lines.slice(at + 1).find(Boolean) ?? "",
    place: `apps/web/${file.replaceAll("\\", "/")}:${line}`,
    retry: `just e2e ${path.posix.basename(file.replaceAll("\\", "/"), ".spec.ts")}`,
  };
}

/** Упавшие тесты и сценарии приложения. */
export function webFailures(output) {
  const lines = linesOf(output);
  return lines.flatMap((line, at) => {
    if (line.startsWith("FAIL ") && line.includes(" > ")) return [unitFailure(lines, at)];
    return /^\d+\) \[/.test(line) && line.includes(" › ") ? [scenarioFailure(lines, at)] : [];
  });
}

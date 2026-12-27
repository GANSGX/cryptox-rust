// Запускает обычные тесты и сценарии в браузере, складывает покрытие и не пропускает меньше порога.
// GitHub делает это по частям на разных машинах: unit, scenarios --shard=1/4, total.
import { spawn } from "node:child_process";
import { once } from "node:events";
import { existsSync, readdirSync, rmSync } from "node:fs";
import path from "node:path";
import MCR from "monocart-coverage-reports";
import { inspect, outputDir } from "../coverage.options.mjs";

const REQUIRED_PERCENT = 95;

const [part, ...args] = process.argv.slice(2);
/** Сценарии требуют собранного сервера: `cargo build --release --bin cryptox_server`. */
const RUNS = {
  unit: { dir: "unit", command: ["node_modules/vitest/vitest.mjs", "run", "--coverage"] },
  scenarios: {
    dir: "e2e",
    command: ["node_modules/@playwright/test/cli.js", "test", "--project=chromium", "--project=chrome", ...args],
  },
};
if (part && part !== "total" && !RUNS[part]) throw new Error(`Нет такой части: ${part}`);

async function run({ dir, command }) {
  rmSync(outputDir(dir), { recursive: true, force: true });
  const env = { ...process.env, CRYPTOX_COVERAGE: "1" };
  const [code] = await once(spawn(process.execPath, command, { stdio: "inherit", env }), "close");
  return code;
}

/** Папки с покрытием: свои или скачанные с других машин в `coverage/parts`. */
function measured() {
  const parts = outputDir("parts");
  const names = existsSync(parts) ? readdirSync(parts).map((name) => path.join(parts, name)) : [];
  return (part ? names : [outputDir("unit"), outputDir("e2e")]).map((dir) => path.join(dir, "raw"));
}

async function total() {
  const { summary } = await MCR({
    ...inspect,
    inputDir: measured(),
    outputDir: outputDir("total"),
    // Файл, который не открыл ни один тест, тоже считается
    all: { dir: ["src"], filter: (file) => inspect.sourceFilter(file) },
    reports: ["lcovonly", "json-summary"],
  }).generate();

  const { pct, covered, total: lines } = summary.lines;
  console.log(`Покрытие приложения: ${pct}% (${covered} из ${lines} строк)`);
  if (pct >= REQUIRED_PERCENT) return;
  console.error(`Нужно не меньше ${REQUIRED_PERCENT}%`);
  process.exit(1);
}

if (part !== "total") {
  // Друг от друга не зависят, поэтому идут одновременно
  const codes = await Promise.all((part ? [RUNS[part]] : Object.values(RUNS)).map(run));
  if (codes.some((code) => code !== 0)) process.exit(1);
}
if (!part || part === "total") await total();

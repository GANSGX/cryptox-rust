// Запускает обычные тесты и сценарии в браузере, складывает покрытие и не пропускает меньше порога.
import { spawn } from "node:child_process";
import { once } from "node:events";
import { rmSync } from "node:fs";
import MCR from "monocart-coverage-reports";
import { inspect, outputDir } from "../coverage.options.mjs";

const REQUIRED_PERCENT = 95;

/** Сценарии требуют собранного сервера: `cargo build --release --bin cryptox_server`. */
const STEPS = [
  ["node_modules/vitest/vitest.mjs", "run", "--coverage"],
  ["node_modules/@playwright/test/cli.js", "test", "--project=chromium", "--project=chrome"],
];

rmSync(outputDir("unit"), { recursive: true, force: true });
rmSync(outputDir("e2e"), { recursive: true, force: true });
// Друг от друга не зависят, поэтому идут одновременно
const codes = await Promise.all(
  STEPS.map(async (step) => {
    const env = { ...process.env, CRYPTOX_COVERAGE: "1" };
    const [code] = await once(spawn(process.execPath, step, { stdio: "inherit", env }), "close");
    return code;
  }),
);
if (codes.some((code) => code !== 0)) process.exit(1);

const { summary } = await MCR({
  ...inspect,
  inputDir: [`${outputDir("unit")}/raw`, `${outputDir("e2e")}/raw`],
  outputDir: outputDir("total"),
  // Файл, который не открыл ни один тест, тоже считается
  all: { dir: ["src"], filter: (file) => inspect.sourceFilter(file) },
  reports: ["lcovonly", "json-summary"],
}).generate();

const { pct, covered, total } = summary.lines;
console.log(`Покрытие приложения: ${pct}% (${covered} из ${total} строк)`);
if (pct < REQUIRED_PERCENT) {
  console.error(`Нужно не меньше ${REQUIRED_PERCENT}%`);
  process.exit(1);
}

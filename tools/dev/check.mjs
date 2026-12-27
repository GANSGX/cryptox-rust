// Проверяет то, на что повлияли правки: just check. Всё целиком: just check-all, быстрые: just quick.
import { spawn } from "node:child_process";
import { mkdirSync, writeFileSync } from "node:fs";
import path from "node:path";
import { EVERYTHING, localAreas } from "../ci/affected.mjs";
import { bar, color, show } from "./screen.mjs";
import { plain, stepsFor } from "./steps.mjs";

const LOGS = path.resolve(import.meta.dirname, "../../target/check");
const TAIL_LINES = 25;

function run({ program, args, cwd }) {
  return new Promise((resolve) => {
    const child = spawn(program, args.map(String), { cwd, env: { ...process.env, NO_COLOR: "1", CARGO_TERM_COLOR: "never" } });
    let output = "";
    const keep = (chunk) => (output += chunk);
    child.stdout.setEncoding("utf8").on("data", keep);
    child.stderr.setEncoding("utf8").on("data", keep);
    child.on("error", (err) => resolve({ isOk: false, output: `${program}: ${err.message}` }));
    child.on("close", (code) => resolve({ isOk: code === 0, output }));
  });
}

/** Останавливается на первой неудаче: дальнейшее от неё зависит. */
async function inOrder(commands) {
  const results = [];
  for (const command of commands) {
    results.push(await run(command));
    if (!results.at(-1).isOk) break;
  }
  return results;
}

function noteOf(step) {
  // Без покрытия сценарии не считаются законченными, поэтому полоса важнее числа тестов
  if (step.percent) return `${bar(step.percent)} ${step.percent.toFixed(1)}%`;
  if (step.failed.length > 0) return `не прошло: ${step.failed.length}`;
  return step.count ? `${step.count} тестов` : (step.about ?? "");
}

async function perform(step) {
  step.state = "running";
  step.startedAt = Date.now();
  const results = step.isParallel ? await Promise.all(step.commands.map(run)) : await inOrder(step.commands);
  const isOk = results.every((result) => result.isOk);
  step.output = results.map((result) => plain(result.output)).join("");
  step.endedAt = Date.now();
  step.state = isOk ? "passed" : "failed";
  step.failed = isOk ? [] : (step.failures?.(step.output) ?? []);
  step.percent = step.coverage?.(step.output);
  step.count = step.tests?.(step.output);
  step.note = noteOf(step);
  step.log = path.join(LOGS, `${step.title.replaceAll(" ", "-")}.log`);
  writeFileSync(step.log, step.output);
}

function explain(step) {
  console.log(`\n${color.bad(step.title)}`);
  if (step.failed.length === 0) {
    const tail = step.output.trimEnd().split("\n").slice(-TAIL_LINES);
    console.log(tail.join("\n"));
  }
  for (const { title, details, place, retry } of step.failed) {
    console.log(`\n${color.bad("✗")} ${color.bold(title)}`);
    if (details) console.log(`  ${details.replaceAll("\n", "\n  ")}`);
    if (place) console.log(`  ${color.accent(place)}`);
    if (retry) console.log(`  ${color.dim(`повторить только его: ${retry}`)}`);
  }
  console.log(color.dim(`весь вывод: ${path.relative(process.cwd(), step.log)}`));
}

mkdirSync(LOGS, { recursive: true });
const isQuick = process.argv.includes("--quick");
const steps = stepsFor(isQuick || process.argv.includes("--all") ? EVERYTHING : localAreas(), isQuick);
if (steps.length === 0) {
  console.log("Код не менялся, проверять нечего. Проверить всё: just check-all");
  process.exit(0);
}
console.log("");
const screen = show(steps);
for (const step of steps) {
  await perform(step);
  screen.done(step);
}
screen.stop();

// Показывается на дашборде
const summary = steps.map((step) => ({
  title: step.title,
  is_ok: step.state === "passed",
  tests: step.count ?? null,
  coverage: step.percent ?? null,
}));
writeFileSync(path.join(LOGS, "result.json"), JSON.stringify({ at_ms: Date.now(), steps: summary }));

const failed = steps.filter((step) => step.state === "failed");
failed.forEach(explain);
if (failed.length > 0) process.exit(1);
console.log(`\n${color.good("Всё в порядке")}`);

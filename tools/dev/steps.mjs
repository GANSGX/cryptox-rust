// Что проверяется и как понять результат каждой проверки.
import path from "node:path";
import * as reports from "./reports.mjs";

const root = path.resolve(import.meta.dirname, "../..");
const web = path.join(root, "apps/web");

const cargo = (...args) => ({ program: "cargo", args, cwd: root });
const node = (...args) => ({ program: process.execPath, args, cwd: web });
const tsc = (...args) => node("node_modules/typescript/bin/tsc", "--noEmit", ...args);

const plain = (output) => output.replaceAll(/\x1b\[[\d;]*[A-Za-z]/g, "");

const style = {
  title: "стиль и типы",
  // Друг от друга не зависят
  isParallel: true,
  commands: [
    cargo("fmt", "--all", "--check"),
    tsc(),
    tsc("-p", "tsconfig.tests.json"),
    cargo("clippy", "--workspace", "--all-targets", "--locked", "--quiet", "--", "-D", "warnings"),
  ],
  about: "Rust и приложение",
};
const unit = {
  title: "тесты приложения",
  commands: [node("node_modules/vitest/vitest.mjs", "run")],
  tests: reports.unitTests,
  failures: reports.webFailures,
};
const server = {
  title: "сервер",
  commands: [
    cargo("llvm-cov", "nextest", "--workspace", "--locked", "--no-fail-fast", "--summary-only", "--fail-under-lines", reports.REQUIRED_PERCENT),
  ],
  coverage: reports.serverCoverage,
  tests: reports.serverTests,
  failures: reports.serverFailures,
};
const browser = {
  title: "приложение",
  commands: [cargo("build", "--release", "--locked", "--quiet", "--bin", "cryptox_server", "--bin", "cryptox_watch"), node("scripts/coverage.mjs")],
  coverage: reports.webCoverage,
  tests: reports.scenarios,
  failures: reports.webFailures,
};

/** `areas` приходит из tools/ci/affected.mjs. */
export function stepsFor(areas, isQuick) {
  const isNeeded = (...names) => names.some((name) => areas.includes(name));
  const steps = [
    isNeeded("server", "unit") && style,
    isNeeded("server") && !isQuick && server,
    // Обычные тесты входят и в проверку покрытия
    isNeeded("app") && !isQuick && browser,
    isNeeded("unit") && (isQuick || !isNeeded("app")) && unit,
  ];
  return steps.filter(Boolean).map((step) => ({ ...step, state: "waiting" }));
}

export { plain };

// Что проверяется и как понять результат каждой проверки.
import path from "node:path";

const root = path.resolve(import.meta.dirname, "../..");
const web = path.join(root, "apps/web");
export const REQUIRED_PERCENT = 95;

const cargo = (...args) => ({ program: "cargo", args, cwd: root });
const node = (...args) => ({ program: process.execPath, args, cwd: web });
const tsc = (...args) => node("node_modules/typescript/bin/tsc", "--noEmit", ...args);

const plain = (output) => output.replaceAll(/\x1b\[[\d;]*[A-Za-z]/g, "");

const numberIn = (pattern) => (output) => {
  const found = pattern.exec(output)?.[1];
  return found === undefined ? undefined : Number(found);
};
const serverCoverage = numberIn(/^TOTAL(?:\s+\d+\s+\d+\s+[\d.]+%){2}\s+\d+\s+\d+\s+([\d.]+)%/m);
const webCoverage = numberIn(/Покрытие приложения: ([\d.]+)%/);

/** Все тесты прошли, но проверено меньше нужного: где тестов не хватает сильнее всего. */
function shortfall(output) {
  const percent = serverCoverage(output);
  if (percent === undefined || percent >= REQUIRED_PERCENT) return [];
  const files = [...output.matchAll(/^(\S+\.rs)(?:\s+\d+\s+\d+\s+[\d.]+%){2}\s+\d+\s+(\d+)\s+[\d.]+%/gm)]
    .map(([, file, missed]) => ({ file, missed: Number(missed) }))
    .sort((a, b) => b.missed - a.missed)
    .slice(0, 5);
  return [
    {
      title: `проверено ${percent}% кода, а нужно ${REQUIRED_PERCENT}%`,
      details: files.map(({ file, missed }) => `${String(missed).padStart(4)} строк без проверки  ${file}`).join("\n"),
    },
  ];
}

/** Упавшие тесты сервера: имя, что случилось, где и как повторить. */
function serverFailures(output) {
  const names = new Set([...output.matchAll(/^\s+(?:FAIL|TIMEOUT|SIGABRT) \[.*?\]\s+(?:\(.*?\)\s+)?(.+)$/gm)].map((m) => m[1]));
  if (names.size === 0) return shortfall(output);
  return [...names].map((full) => {
    const name = full.split(" ").at(-1);
    const panic = new RegExp(`thread '${name}'[^\\n]*panicked at ([^\\n]+):\\n([^]*?)(?:\\nnote:|\\n\\n|$)`).exec(output);
    return {
      title: full,
      details: panic?.[2].trim() ?? "",
      place: panic?.[1] ?? "",
      retry: `just test ${name}`,
    };
  });
}

/** Упавшие тесты и сценарии приложения. */
function webFailures(output) {
  const unit = [...output.matchAll(/^\s*FAIL\s+(\S+) > (.+)\n([^\n]*)[^]*?❯ (\S+:\d+:\d+)/gm)].map(
    ([, file, title, details, place]) => ({
      title,
      details,
      place: `apps/web/${place}`,
      retry: `cd apps/web; node node_modules/vitest/vitest.mjs run ${file}`,
    }),
  );
  const scenarios = [
    ...output.matchAll(/^\s+\d+\) \[\w+\] › (\S+?):(\d+):\d+ › (.+?) ─*\s*\n\s*\n?\s*([^\n]+)/gm),
  ].map(([, file, line, title, details]) => ({
    title,
    details,
    place: `apps/web/${file.replaceAll("\\", "/")}:${line}`,
    retry: `just e2e ${path.basename(file, ".spec.ts")}`,
  }));
  return [...unit, ...scenarios];
}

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
  tests: numberIn(/Tests\s+(\d+) passed/),
  failures: webFailures,
};
const server = {
  title: "сервер",
  commands: [
    cargo("llvm-cov", "nextest", "--workspace", "--locked", "--no-fail-fast", "--summary-only", "--fail-under-lines", REQUIRED_PERCENT),
  ],
  coverage: serverCoverage,
  tests: numberIn(/(\d+) tests run/),
  failures: serverFailures,
};
const browser = {
  title: "приложение",
  commands: [cargo("build", "--release", "--locked", "--quiet", "--bin", "cryptox_server", "--bin", "cryptox_watch"), node("scripts/coverage.mjs")],
  coverage: webCoverage,
  tests: numberIn(/^\s+(\d+) passed \(/m),
  failures: webFailures,
};

export const stepsFor = (isQuick) =>
  (isQuick ? [style, unit] : [style, server, browser]).map((step) => ({ ...step, state: "waiting" }));

export { plain };

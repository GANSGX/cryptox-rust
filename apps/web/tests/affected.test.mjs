// Ошибка в отборе опасна: сломанный код прошёл бы в main непроверенным.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "vitest";
import { EVERYTHING, areasFor, areasOnGitHub, outputsFor } from "../../../tools/ci/affected.mjs";
import { problems } from "../../../tools/ci/verdict.mjs";
import { stepsFor } from "../../../tools/dev/steps.mjs";

test("документы ничего не запускают", () => {
  assert.deepEqual(areasFor(["README.md", "docs/architecture/SYSTEM_BLUEPRINT.md", "LICENSE.ru.md", ".agents/rules/01.md", ".github/CODEOWNERS"]), []);
});

test("одного файла с кодом среди документов достаточно, чтобы его проверить", () => {
  assert.deepEqual(areasFor(["README.md", "apps/web/src/main.tsx", "docs/a.md"]), ["app", "unit"]);
});

test("код сервера и шифрования проверяется всюду, где работает", () => {
  for (const file of ["crates/cryptox-e2ee/src/chat.rs", "crates/cryptox-proto/src/lib.rs", "services/edge-gateway/src/ops/send.rs"]) {
    assert.deepEqual(areasFor([file]), ["server", "windows", "app", "unit"], file);
  }
});

test("тесты сервера не запускают браузер", () => {
  for (const file of ["services/edge-gateway/tests/auth_flow.rs", "crates/cryptox-e2ee-wasm/src/tests/chat.rs", "tools/key-log-auditor/src/main.rs"]) {
    assert.deepEqual(areasFor([file]), ["server", "windows"], file);
  }
});

test("страница, встроенная в программу, проверяется вместе с ней", () => {
  assert.deepEqual(areasFor(["services/edge-gateway/src/ui.html"]), ["server", "app", "unit"]);
});

test("новые библиотеки проверяются на уязвимости", () => {
  for (const file of ["Cargo.lock", "services/watch-svc/Cargo.toml", "apps/web/pnpm-lock.yaml", ".cargo/audit.toml"]) {
    assert.ok(areasFor([file]).includes("libraries"), file);
  }
});

test("незнакомый файл и сами правила проверок запускают всё", () => {
  for (const file of ["Dockerfile", "rust-toolchain.toml", ".github/workflows/checks.yml", ".github/workflows/new.yml", "tools/ci/affected.mjs"]) {
    assert.deepEqual(areasFor([file]), EVERYTHING, file);
  }
});

test("если сравнить не с чем, запускается всё", () => {
  const fail = () => {
    throw new Error("fatal: bad object");
  };
  assert.deepEqual(areasOnGitHub({ event: "push", base: "0000" }, fail), EVERYTHING);
  assert.deepEqual(areasOnGitHub({ event: "workflow_dispatch" }, fail), EVERYTHING);
});

test("ночью проверяется всё, а без изменений только уязвимости", () => {
  assert.deepEqual(areasOnGitHub({ event: "schedule" }, undefined, () => false), EVERYTHING);
  assert.deepEqual(areasOnGitHub({ event: "schedule" }, undefined, () => true), ["libraries"]);
});

/** Ответы всех проверок, как их отдаёт GitHub. */
function needs(areas, results = {}) {
  const outputs = outputsFor(areas);
  const run = (isNeeded) => ({ result: isNeeded ? "success" : "skipped" });
  return {
    changes: { result: "success", outputs },
    server: run(outputs.server !== "[]"),
    app: run(areas.includes("unit")),
    scenarios: run(areas.includes("app")),
    coverage: run(areas.includes("app")),
    vulnerabilities: run(areas.includes("libraries")),
    ...results,
  };
}

test("лишнее можно пропустить", () => {
  for (const areas of [[], ["unit"], ["server", "windows"], EVERYTHING]) assert.deepEqual(problems(needs(areas)), []);
});

test("нужную проверку пропустить нельзя, даже если она не упала, а не запустилась", () => {
  const skipped = { result: "skipped" };
  assert.deepEqual(problems(needs(["app", "unit"], { scenarios: skipped, coverage: skipped })), ["scenarios: skipped", "coverage: skipped"]);
  assert.deepEqual(problems(needs(["server"], { server: { result: "cancelled" } })), ["server: cancelled"]);
  assert.deepEqual(problems(needs([], { app: { result: "failure" } })), ["app: failure"]);
});

test("без ответа, что проверять, вливать нельзя", () => {
  assert.equal(problems(needs([], { changes: { result: "failure" } })).length, 1);
  assert.equal(problems({}).length, 1);
  assert.equal(problems(needs([], { changes: { result: "success", outputs: {} } })).length, 5);
});

test("обязательная проверка ждёт все остальные", () => {
  const workflow = readFileSync(new URL("../../../.github/workflows/checks.yml", import.meta.url), "utf8").replaceAll("\r\n", "\n");
  const jobs = [...workflow.slice(workflow.indexOf("\njobs:")).matchAll(/^ {2}([\w-]+):$/gm)].map(([, name]) => name);
  const waited = /^ {2}ready:\n(?:.*\n)*? {4}needs: \[(.+)\]$/m.exec(workflow)?.[1].split(", ");
  assert.deepEqual(waited, jobs.filter((name) => name !== "ready"));
  assert.deepEqual(waited, Object.keys(needs([])));
});

test("just check запускает только нужное, а just quick не запускает долгое", () => {
  const titles = (...args) => stepsFor(...args).map((step) => step.title);
  assert.deepEqual(titles([], false), []);
  assert.deepEqual(titles(["unit"], false), ["стиль и типы", "тесты приложения"]);
  assert.deepEqual(titles(["server", "windows"], false), ["стиль и типы", "сервер"]);
  assert.deepEqual(titles(["app", "unit"], false), ["стиль и типы", "приложение"]);
  assert.deepEqual(titles(EVERYTHING, false), ["стиль и типы", "сервер", "приложение"]);
  assert.deepEqual(titles(EVERYTHING, true), ["стиль и типы", "тесты приложения"]);
});

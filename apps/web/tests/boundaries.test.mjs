// Держит границы между частями приложения. Правила: docs/architecture/adr/0006-modular-monolith.md
import assert from "node:assert/strict";
import { globSync, readFileSync } from "node:fs";
import path from "node:path";
import { test } from "vitest";

const src = path.resolve(import.meta.dirname, "../src");
const IMPORT = /(?:from|import)\s*\(?\s*"(\.[^"]+)"/g;

/** Часть приложения: lib, components, watch или отдельный модуль. */
function partOf(file) {
  const [folder, name] = file.split("/");
  return folder === "modules" ? `modules/${name}` : folder;
}

/** Что части разрешено брать, кроме себя и картинок. */
function allowedFor(part) {
  if (part === "modules/messaging") return /^(lib|components|modules\/(?!auth$).+)$/;
  if (part.startsWith("modules/")) return /^(lib|components|modules\/shared)$/;
  if (part === "components") return /^lib$/;
  // lib и страницы наблюдения ни от чего в приложении не зависят
  return /^$/;
}

/** Связи, которых быть не должно. `files`: путь от src и текст. */
function forbidden(files) {
  return files.flatMap(([file, text]) => {
    const part = partOf(file);
    // main.tsx и App.tsx собирают приложение из всех частей
    if (!file.includes("/")) return [];
    return [...text.matchAll(IMPORT)]
      .map(([, target]) => partOf(path.posix.join(path.posix.dirname(file), target)))
      .filter((target) => target !== part && target !== "assets" && !target.endsWith(".css") && !allowedFor(part).test(target))
      .map((target) => `${file} -> ${target}`);
  });
}

test("части приложения берут друг у друга только разрешённое", () => {
  const files = globSync("**/*.{ts,tsx}", { cwd: src }).map((file) => file.replaceAll("\\", "/"));
  assert.ok(files.length > 100);
  assert.deepEqual(forbidden(files.map((file) => [file, readFileSync(path.join(src, file), "utf8")])), []);
});

test("запрещённая связь видна", () => {
  const found = forbidden([
    ["lib/errors.ts", 'import { a } from "../modules/voice/a";'],
    ["modules/voice/b.ts", 'import type { B } from "../messaging/b";\nimport { ok } from "../shared/ok";'],
    ["modules/shared/c.ts", 'const c = await import("../voice/c");'],
    ["modules/messaging/d.ts", 'import { d } from "../voice/d";'],
    ["watch/status/e.ts", 'import { e } from "../../lib/e";'],
  ]);
  assert.deepEqual(found, [
    "lib/errors.ts -> modules/voice",
    "modules/voice/b.ts -> modules/messaging",
    "modules/shared/c.ts -> modules/voice",
    "watch/status/e.ts -> lib",
  ]);
});

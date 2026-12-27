// Библиотека с неподходящей лицензией могла бы потребовать открыть код или запретить продажу.
import assert from "node:assert/strict";
import { test } from "vitest";

const { isAllowed } = await import("../../../tools/dev/notices.mjs");

test("подходят лицензии, которые разрешают закрытый и платный продукт", () => {
  for (const license of [
    "MIT",
    "MIT/Apache-2.0",
    "MPL-2.0",
    "Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT",
    "(MIT OR Apache-2.0) AND Unicode-3.0",
    "MIT OR Apache-2.0 OR LGPL-2.1-or-later",
    "ISC AND (Apache-2.0 OR (GPL-3.0-only AND MIT))",
  ]) {
    assert.ok(isAllowed(license), license);
  }
});

test("остальные не проходят, даже в составе сложного условия", () => {
  for (const license of [
    "",
    "GPL-3.0-only",
    "AGPL-3.0-or-later",
    "UNLICENSED",
    "MIT AND GPL-3.0-only",
    "MIT AND (LGPL-2.1-only OR GPL-2.0-only)",
    "(MIT",
  ]) {
    assert.equal(isAllowed(license), false, license);
  }
});

// Что just check показывает человеку по выводу программ.
import { expect, test } from "vitest";
import * as reports from "../../../tools/dev/reports.mjs";

const table = (percent) => `
     Summary [  39.206s] 244 tests run: 244 passed, 0 skipped
Filename            Regions    Missed Regions     Cover   Functions  Missed Functions  Executed       Lines      Missed Lines     Cover    Branches   Missed Branches     Cover
services\\edge\\router.rs     73      5    93.15%     12      0   100.00%      71      21   70.42%      0      0      -
crates\\e2ee\\chat.rs        113      2    98.23%     25      0   100.00%     102       0   100.00%     0      0      -
services\\edge\\tcp.rs        73      5    93.15%     12      0   100.00%     171      45   73.68%      0      0      -
TOTAL                      13919   1368    90.17%   1718    140    91.85%   12208     599   ${percent}%      0      0      -
`;

test("числа берутся из итоговых строк", () => {
  expect(reports.serverCoverage(table("95.09"))).toBe(95.09);
  expect(reports.serverTests(table("95.09"))).toBe(244);
  expect(reports.serverFailures(table("95.09"))).toEqual([]);
  const web = " Test Files  13 passed (13)\n      Tests  1 failed | 70 passed (71)\n\n  65 passed (3.1m)\nПокрытие приложения: 95.9%\n";
  expect([reports.unitTests(web), reports.scenarios(web), reports.webCoverage(web)]).toEqual([70, 65, 95.9]);
  expect([reports.unitTests(""), reports.scenarios(""), reports.webCoverage(""), reports.serverTests("")]).toEqual(
    Array(4).fill(undefined),
  );
});

test("при нехватке покрытия названы самые непроверенные файлы", () => {
  const [{ title, details }] = reports.serverFailures(table("94.77"));
  expect(title).toBe("проверено 94.77% кода, а нужно 95%");
  expect(details.split("\n")).toEqual([
    "  45 строк без проверки  services\\edge\\tcp.rs",
    "  21 строк без проверки  services\\edge\\router.rs",
  ]);
});

test("упавший тест сервера показан один раз, с причиной и местом", () => {
  const output = `
        PASS [   1.784s] (10/17) edge-gateway::damaged_database nothing_is_written
        FAIL [   1.526s] ( 8/17) edge-gateway::partial_failures a_password_is_not_lost
  stderr ───

    thread 'a_password_is_not_lost' (17324) panicked at services\\edge-gateway\\tests\\partial_failures.rs:156:5:
    человеку не сказали
    note: run with \`RUST_BACKTRACE=1\`

        FAIL [   1.526s] ( 8/17) edge-gateway::partial_failures a_password_is_not_lost
     TIMEOUT [  60.000s] ( 9/17) edge-gateway admin_commands::tests::slow
`;
  expect(reports.serverFailures(output)).toEqual([
    {
      title: "edge-gateway::partial_failures a_password_is_not_lost",
      details: "человеку не сказали",
      place: "services\\edge-gateway\\tests\\partial_failures.rs:156:5",
      retry: "just test a_password_is_not_lost",
    },
    {
      title: "edge-gateway admin_commands::tests::slow",
      details: "",
      place: "",
      retry: "just test admin_commands::tests::slow",
    },
  ]);
});

test("упавшие тесты и сценарии приложения ведут к своей строке", () => {
  const output = `
 FAIL  tests/watch.test.mjs > числа читаются
AssertionError: expected 1 to be 2
 ❯ tests/watch.test.mjs:15:10

  1) [chromium] › e2e\\failures.spec.ts:25:1 › правка возвращается ─────

    Test timeout of 90000ms exceeded.

  1 failed
    [chromium] › e2e\\failures.spec.ts:25:1 › правка возвращается ─────
`;
  expect(reports.webFailures(output)).toEqual([
    {
      title: "числа читаются",
      details: "AssertionError: expected 1 to be 2",
      place: "apps/web/tests/watch.test.mjs:15:10",
      retry: "cd apps/web; node node_modules/vitest/vitest.mjs run tests/watch.test.mjs",
    },
    {
      title: "правка возвращается",
      details: "Test timeout of 90000ms exceeded.",
      place: "apps/web/e2e/failures.spec.ts:25",
      retry: "just e2e failures",
    },
  ]);
});

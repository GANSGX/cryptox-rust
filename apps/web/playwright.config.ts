import { availableParallelism } from "node:os";
import { defineConfig, devices } from "@playwright/test";

const PORT = 8099;
const origin = `http://localhost:${PORT}`;
/** Для покрытия страница берётся из исходников, а сервер за ней тот же самый. */
const withCoverage = Boolean(process.env.CRYPTOX_COVERAGE);
const BACKEND_PORT = withCoverage ? PORT - 1 : PORT;
/** Рядом работает и наблюдение: публичный статус и дашборд. */
const WATCH_PORT = PORT - 2;
const WATCH_ADMIN_PORT = PORT - 3;
/** Внутренний адрес сервера, который опрашивает наблюдение. */
const INTERNAL_PORT = PORT - 4;
const watcher = `http://localhost:${WATCH_ADMIN_PORT}`;

const backend = {
  command: `node e2e/support/server.mjs ${BACKEND_PORT} ${INTERNAL_PORT}`,
  url: `http://localhost:${BACKEND_PORT}/healthz`,
  // Чужой сервер на этом порту означал бы проверку не той сборки
  reuseExistingServer: false,
  timeout: 30_000,
};
const observer = {
  command: `node e2e/support/watch.mjs ${BACKEND_PORT} ${INTERNAL_PORT} ${WATCH_PORT} ${WATCH_ADMIN_PORT}`,
  url: `${watcher}/api/status`,
  reuseExistingServer: false,
  timeout: 30_000,
};
const sources = {
  command: `node node_modules/vite/bin/vite.js --host 127.0.0.1 --port ${PORT} --strictPort`,
  url: `http://127.0.0.1:${PORT}`,
  env: { CRYPTOX_DEV_SERVER: `http://127.0.0.1:${BACKEND_PORT}`, CRYPTOX_DEV_WATCHER: watcher },
  reuseExistingServer: false,
  timeout: 90_000,
};

process.env.CRYPTOX_STATUS_PAGE = withCoverage ? `${origin}/status.html` : `http://localhost:${WATCH_PORT}/`;
process.env.CRYPTOX_DASHBOARD_PAGE = withCoverage ? `${origin}/dashboard.html` : `${watcher}/`;

/** Сценарии идут через настоящий сервер с пустой базой, которая после них удаляется. */
export default defineConfig({
  testDir: "e2e",
  outputDir: "test-results",
  fullyParallel: true,
  forbidOnly: Boolean(process.env.CI),
  // Повтор прятал бы сценарии, которые проходят через раз
  retries: 0,
  // В каждом сценарии по два окна и настоящее шифрование, поэтому не больше половины ядер
  workers: Math.max(2, Math.min(6, Math.floor(availableParallelism() / 2))),
  timeout: 90_000,
  expect: { timeout: 15_000 },
  reporter: process.env.CI ? [["list"], ["html", { open: "never" }]] : [["list"]],
  globalTeardown: withCoverage ? "./e2e/support/coverageReport.ts" : undefined,
  use: { baseURL: origin, locale: "ru-RU", trace: "retain-on-failure" },
  projects: [
    {
      name: "chromium",
      testIgnore: "video.spec.ts",
      use: {
        ...devices["Desktop Chrome"],
        launchOptions: {
          // Вместо микрофона ровный писк, разрешение на запись уже дано
          args: ["--use-fake-ui-for-media-stream", "--use-fake-device-for-media-stream"],
        },
      },
    },
    // Сборка Chromium из набора не знает H.264, поэтому видео проверяет обычный Chrome
    { name: "chrome", testMatch: "video.spec.ts", use: { ...devices["Desktop Chrome"], channel: "chrome" } },
    {
      name: "webkit",
      // Поддельного микрофона и буфера обмена у этой сборки нет
      testIgnore: ["video.spec.ts", "voice.spec.ts"],
      grepInvert: /копируется/,
      use: devices["Desktop Safari"],
      // Рисует на процессоре: рядом со вторым окном не успевает
      workers: 1,
      // В Windows один щелчок занимает у неё до 17 секунд
      timeout: 300_000,
    },
  ],
  webServer: withCoverage ? [backend, observer, sources] : [backend, observer],
});

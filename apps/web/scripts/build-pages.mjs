// Собирает страницы и кладёт их туда, откуда их встраивают программы.
import { spawn } from "node:child_process";
import { once } from "node:events";
import { readFileSync, writeFileSync } from "node:fs";
import path from "node:path";
import { setTimeout as pause } from "node:timers/promises";

const services = path.resolve(import.meta.dirname, "../../../services");
const PAGES = [
  ["index", "edge-gateway/src/ui.html"],
  ["status", "watch-svc/src/status.html"],
  ["dashboard", "watch-svc/src/dashboard.html"],
];

// Друг от друга не зависят
const codes = await Promise.all(
  PAGES.map(async ([page]) => {
    const env = { ...process.env, CRYPTOX_PAGE: page };
    const build = spawn(process.execPath, ["node_modules/vite/bin/vite.js", "build"], { stdio: "inherit", env });
    const [code] = await once(build, "close");
    return code;
  }),
);
if (codes.some((code) => code !== 0)) process.exit(1);
for (const [page, target] of PAGES) await replace(path.join(services, target), readFileSync(`dist/${page}/${page}.html`));

/** Одинаковую страницу не трогает: иначе программы зря собирались бы заново. */
async function replace(target, page) {
  if (readFileSync(target).equals(page)) return;
  for (let attempt = 1; ; attempt += 1) {
    try {
      writeFileSync(target, page);
      return;
    } catch (error) {
      // В Windows файл может на мгновение занять антивирус или сборка
      if (attempt === 5) throw error;
      await pause(attempt * 300);
    }
  }
}

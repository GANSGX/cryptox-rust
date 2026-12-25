// Живое состояние сервера в терминале: just top.
import { emitKeypressEvents } from "node:readline";
import { color } from "./screen.mjs";
import { render } from "./topScreen.mjs";

const url = process.env.CRYPTOX_WATCH_PAGE ?? "http://127.0.0.1:9091";
const REFRESH_MS = 2_000;
const view = { overview: null, lines: [], journalError: null, onlyErrors: false, search: "", isTyping: false, peaks: {} };

async function load(path) {
  const reply = await fetch(`${url}${path}`, { signal: AbortSignal.timeout(5_000) });
  const body = await reply.json();
  if (!reply.ok) throw new Error(body.error);
  return body;
}

async function refresh() {
  view.overview = await load("/api/overview");
  const query = new URLSearchParams({ hours: "24", level: view.onlyErrors ? "errors" : "all", text: view.search });
  try {
    view.lines = await load(`/api/journal?${query}`);
    view.journalError = null;
  } catch (err) {
    view.lines = [];
    view.journalError = err.message;
  }
}

const isLive = Boolean(process.stdout.isTTY && process.stdin.isTTY);

function draw() {
  const { columns = 100, rows = 30 } = process.stdout;
  const lines = render(view, Math.min(columns, 120), isLive ? rows - 1 : rows);
  // Поверх старого, а не с чистого листа: так экран не мигает
  if (isLive) process.stdout.write(`\x1b[H${lines.map((line) => `${line}\x1b[K`).join("\n")}\x1b[J`);
  else console.log(lines.join("\n"));
}

function leave(code, message) {
  if (isLive) process.stdout.write("\x1b[?25h\x1b[?1049l");
  if (message) console.error(message);
  process.exit(code);
}

async function update() {
  try {
    await refresh();
    draw();
  } catch {
    leave(1, `${color.bad("Наблюдение не отвечает")} по адресу ${url}\nЗапустите его в другом окне: just watch`);
  }
}

function onKey(text, key) {
  if (key.ctrl && key.name === "c") leave(0);
  if (view.isTyping) {
    if (key.name === "return") view.isTyping = false;
    else if (key.name === "escape") Object.assign(view, { isTyping: false, search: "" });
    else if (key.name === "backspace") view.search = [...view.search].slice(0, -1).join("");
    else if (text && !key.ctrl && !key.meta && text >= " ") view.search += text;
  } else if (text === "/") view.isTyping = true;
  // Русская раскладка: те же клавиши
  else if (key.name === "q" || text === "й") leave(0);
  else if (key.name === "e" || text === "у") view.onlyErrors = !view.onlyErrors;
  else return;
  draw();
  void update();
}

if (isLive) {
  process.stdout.write("\x1b[?1049h\x1b[?25l");
  emitKeypressEvents(process.stdin);
  process.stdin.setRawMode(true).on("keypress", onKey);
  process.stdout.on("resize", draw);
}
await update();
if (isLive) setInterval(update, REFRESH_MS);

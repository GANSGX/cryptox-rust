// Рисует ход проверок в терминале.
const isLive = Boolean(process.stdout.isTTY) && !process.env.CI;
const hasColor = !process.env.NO_COLOR && (isLive || Boolean(process.env.CI));

const paint = (code) => (text) => (hasColor ? `\x1b[${code}m${text}\x1b[0m` : String(text));
export const color = {
  dim: paint(90),
  good: paint(32),
  bad: paint(31),
  warning: paint(33),
  accent: paint(36),
  bold: paint(1),
};

const FRAMES = "⠋⠙⠹⠸⠼⠴⠦⠧⠇⠏";
const MARKS = {
  waiting: () => color.dim("·"),
  running: (tick) => color.accent(FRAMES[tick % FRAMES.length]),
  passed: () => color.good("✓"),
  failed: () => color.bad("✗"),
  skipped: () => color.dim("–"),
};
const BAR_WIDTH = 24;

const seconds = (ms) => `${Math.round(ms / 1_000)} с`;

export function bar(percent) {
  const filled = Math.round((BAR_WIDTH * percent) / 100);
  return color.accent("█".repeat(filled)) + color.dim("░".repeat(BAR_WIDTH - filled));
}

function row(step, tick) {
  const spent = step.startedAt ? seconds((step.endedAt ?? Date.now()) - step.startedAt) : "";
  // Полоса покрытия содержит невидимые коды цвета, поэтому выравнивается по видимой длине
  const note = step.note ?? "";
  const visible = note.replaceAll(/\x1b\[\d+m/g, "").length;
  const gap = " ".repeat(Math.max(1, 40 - visible));
  return `${MARKS[step.state](tick)} ${step.title.padEnd(20)}${note}${gap}${color.dim(spent)}`;
}

/** Обновляет таблицу на месте, а там, где это невозможно, печатает строку по готовности. */
export function show(steps) {
  if (!isLive) {
    return {
      done: (step) => console.log(row(step, 0)),
      stop() {},
    };
  }
  let tick = 0;
  const draw = () => {
    if (tick > 0) process.stdout.write(`\x1b[${steps.length}A`);
    tick += 1;
    for (const step of steps) process.stdout.write(`\x1b[2K${row(step, tick)}\n`);
  };
  draw();
  const timer = setInterval(draw, 120);
  return {
    done() {},
    stop() {
      clearInterval(timer);
      draw();
    },
  };
}

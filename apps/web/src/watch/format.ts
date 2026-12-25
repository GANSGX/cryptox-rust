/** Числа, время и промежутки так, как их пишут по-русски. */
const MINUTE = 60_000;
const HOUR = 60 * MINUTE;
const DAY = 24 * HOUR;

const whole = new Intl.NumberFormat("ru-RU", { maximumFractionDigits: 0 });
const precise = new Intl.NumberFormat("ru-RU", { maximumFractionDigits: 2 });
const clock = new Intl.DateTimeFormat("ru-RU", { hour: "2-digit", minute: "2-digit" });
const exactClock = new Intl.DateTimeFormat("ru-RU", { hour: "2-digit", minute: "2-digit", second: "2-digit" });
const day = new Intl.DateTimeFormat("ru-RU", { day: "numeric", month: "long" });
/** Дни на сервере считаются по Гринвичу. */
const serverDay = new Intl.DateTimeFormat("ru-RU", { day: "numeric", month: "long", timeZone: "UTC" });

export const formatNumber = (value: number) => (Math.abs(value) < 10 ? precise : whole).format(value);
export const formatPercent = (value: number) => `${precise.format(value)}%`;
/** Вниз, а не до ближайшего: после сбоя нельзя показать ровно 100%. */
export const formatUptime = (value: number) => `${precise.format(Math.floor(value * 100) / 100)}%`;
export const formatClock = (ms: number) => clock.format(ms);
export const formatExactClock = (ms: number) => exactClock.format(ms);
export const formatDay = (ms: number) => day.format(ms);
export const formatServerDay = (ms: number) => serverDay.format(ms);
export const formatMoment = (ms: number) => `${day.format(ms)}, ${clock.format(ms)}`;

export function formatMs(ms: number): string {
  return ms >= 1_000 ? `${precise.format(ms / 1_000)} с` : `${formatNumber(ms)} мс`;
}

/** «2 ч 10 мин»: не больше двух частей. */
export function formatSpan(ms: number): string {
  if (ms < MINUTE) return "меньше минуты";
  const parts = [
    [Math.floor(ms / DAY), "д"],
    [Math.floor((ms % DAY) / HOUR), "ч"],
    [Math.floor((ms % HOUR) / MINUTE), "мин"],
  ] as const;
  const first = parts.findIndex(([count]) => count > 0);
  return parts
    .slice(first, first + 2)
    .filter(([count]) => count > 0)
    .map(([count, unit]) => `${count} ${unit}`)
    .join(" ");
}

export const formatAgo = (ms: number, now: number) =>
  now - ms < MINUTE ? "только что" : `${formatSpan(now - ms)} назад`;

/** 1 раз, 2 раза, 5 раз. */
export function plural(count: number, one: string, few: string, many: string): string {
  const tail = count % 100;
  const last = count % 10;
  if (last === 1 && tail !== 11) return `${count} ${one}`;
  if (last >= 2 && last <= 4 && (tail < 12 || tail > 14)) return `${count} ${few}`;
  return `${count} ${many}`;
}

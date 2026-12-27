import { formatDateSeparatorLabel, formatShortTime } from "../shared/chatFormatters";

/** Открытая вкладка напоминает о себе каждые 15 секунд. */
const ONLINE_MS = 60_000;

/** Например «Вчера в 21:40». */
export function formatMoment(ms: number): string {
  return `${formatDateSeparatorLabel(ms)} в ${formatShortTime(ms)}`;
}

export function formatLastUsed(ms: number, now: number): string {
  return now - ms < ONLINE_MS ? "В сети" : formatMoment(ms);
}

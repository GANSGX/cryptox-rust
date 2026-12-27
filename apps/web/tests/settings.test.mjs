// Когда устройством пользовались в последний раз.
import assert from "node:assert/strict";
import { afterEach, beforeEach, test, vi } from "vitest";

const { formatLastUsed, formatMoment } = await import("../src/modules/settings/deviceTime.ts");
const now = new Date(2026, 11, 27, 15, 0).getTime();
const at = (...parts) => new Date(...parts).getTime();

beforeEach(() => vi.useFakeTimers({ now }));
afterEach(() => vi.useRealTimers());

test("открытая вкладка «в сети», закрытая показывает день и время", () => {
  assert.equal(formatLastUsed(now - 20_000, now), "В сети");
  assert.equal(formatLastUsed(now - 60_000, now), "Сегодня в 14:59");
  assert.equal(formatLastUsed(at(2026, 11, 26, 21, 40), now), "Вчера в 21:40");
  assert.equal(formatLastUsed(at(2026, 10, 3, 9, 5), now), "3 ноября в 09:05");
  assert.equal(formatMoment(at(2026, 11, 28, 14, 5)), "28 декабря в 14:05");
});

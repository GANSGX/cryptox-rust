// Подписи дат, размеров и длительности, которые человек видит в чате.
import assert from "node:assert/strict";
import { afterEach, beforeEach, test, vi } from "vitest";
import { renderToStaticMarkup } from "react-dom/server";

const chat = await import("../src/modules/messaging/chatFormatters.ts");
const voice = await import("../src/modules/voice/voiceFormatters.ts");
const files = await import("../src/modules/attachments/attachmentUtils.ts");

const at = (...parts) => new Date(...parts).getTime();

beforeEach(() => {
  vi.useFakeTimers({ now: new Date(2026, 0, 1, 12, 0) });
});
afterEach(() => vi.useRealTimers());

test("вчера считается по календарю, даже через Новый год", () => {
  assert.equal(chat.formatDateSeparatorLabel(at(2026, 0, 1, 0, 1)), "Сегодня");
  assert.equal(chat.formatDateSeparatorLabel(at(2025, 11, 31, 23, 59)), "Вчера");
  assert.match(chat.formatDateSeparatorLabel(at(2025, 11, 30)), /30 декабря 2025/);
  assert.match(voice.formatVoiceSentTimestampLabel(at(2026, 0, 1, 9, 5)), /^Сегодня в 0?9:05$/);
  assert.match(voice.formatVoiceSentTimestampLabel(at(2025, 11, 31, 23, 59)), /^Вчера в 23:59$/);
  assert.match(voice.formatVoiceSentTimestampLabel(at(2025, 11, 1, 17, 19)), /^1 дек\.? в 17:19$/);
  assert.match(chat.formatSearchResultDate(at(2026, 0, 1, 9, 5)), /^0?9:05$/);
  assert.match(chat.formatSearchResultDate(at(2025, 11, 1)), /1 дек\.? 25/);
  vi.setSystemTime(new Date(2026, 5, 10));
  assert.equal(chat.formatDateSeparatorLabel(at(2026, 4, 2)), "2 мая");
  assert.doesNotMatch(chat.formatSearchResultDate(at(2026, 4, 2)), /26/);
});

test("сообщения склеиваются только у одного автора, подряд и в один день", () => {
  const message = (sender_username, timestamp_ms) => ({ sender_username, timestamp_ms });
  const first = message("anna", at(2026, 0, 1, 10, 0));
  assert.ok(chat.isGroupedWithAdjacent(first, message("anna", at(2026, 0, 1, 10, 1))));
  assert.ok(!chat.isGroupedWithAdjacent(first, message("boris", at(2026, 0, 1, 10, 1))));
  assert.ok(!chat.isGroupedWithAdjacent(first, message("anna", at(2026, 0, 1, 11, 30))));
  assert.ok(!chat.isGroupedWithAdjacent(message("anna", at(2025, 11, 31, 23, 59, 50)), message("anna", at(2026, 0, 1, 0, 0, 5))));
  assert.ok(!chat.isGroupedWithAdjacent(undefined, first));
});

test("найденный текст подсвечен, а разметка в нём остаётся текстом", () => {
  const html = (text, query) => renderToStaticMarkup(chat.renderHighlightedSnippet(text, query));
  const found = html(`${"а".repeat(60)}<b>ДАЧА</b>`, " дача ");
  assert.match(found, /^…/);
  assert.match(found, /<span[^>]*>ДАЧА<\/span>/);
  assert.ok(!found.includes("<b>"));
  assert.equal(html("текст", ""), "текст");
  assert.equal(html("текст", "нет"), "текст");
});

test("календарь начинается с понедельника и знает високосный год", () => {
  const february = chat.buildCalendarDays(2028, 1);
  assert.equal(february.filter(Boolean).length, 29);
  // 1 февраля 2028: вторник
  assert.equal(february.findIndex(Boolean), 1);
  assert.equal(chat.buildCalendarDays(2026, 1).findIndex(Boolean), 6);
});

test("размеры и длительность округляются понятно", () => {
  const sizes = [500, 1_500, 5 * 1024 ** 2, 20 * 1024 ** 2, 1.5 * 1024 ** 3].map(files.formatFileSize);
  assert.deepEqual(sizes, ["500 B", "1 KB", "5.0 MB", "20 MB", "1.5 GB"]);
  assert.deepEqual(["a.tar.gz", ".env", "без точки", "a."].map(files.getFileExtension), ["GZ", "", "", ""]);
  assert.equal(files.formatDuration(65_400), "1:05");
  assert.equal(voice.formatVoiceRecorderTimer(65_289), "1:05,28");
  assert.equal(voice.formatVoiceDurationShort(-5), "0:00");
  assert.equal(voice.formatTopPlayerElapsed(61_000), "01:01");
});

test("фото любых пропорций помещается в чат", () => {
  for (const [width, height] of [[4_000, 100], [100, 9_000], [50, 50], [3_000, 2_000]]) {
    const { w, h } = files.computePhotoDisplaySize(width, height);
    assert.ok(w >= 96 && w <= 340 && h >= 96 && h <= 420, `${width}x${height}: ${w}x${h}`);
  }
  assert.deepEqual(files.computePhotoDisplaySize(0, 0), { w: 280, h: 210 });
});

test("дорожка голосового: 64 столбика, тишина видна, громкое не зашкаливает", () => {
  const bars = (amps) => voice.quantizeWaveformTo64Bars(amps.map((amp) => ({ amp, bornPerfMs: 0 })));
  assert.deepEqual([...bars([])], Array(64).fill(14));
  for (const amps of [[0.5], Array(10).fill(0), Array(1_000).fill(0).map((_, i) => i % 7)]) {
    const result = bars(amps);
    assert.equal(result.length, 64);
    assert.ok(result.every((bar) => bar >= 6));
  }
  const rising = bars(Array.from({ length: 640 }, (_, i) => i / 640));
  assert.ok(rising[63] > rising[32] && rising[32] > rising[2]);
});

test("запись идёт в том формате, который умеет браузер", () => {
  const pick = (...known) => {
    vi.stubGlobal("MediaRecorder", { isTypeSupported: (type) => known.includes(type) });
    const type = voice.pickSupportedVoiceMimeType();
    vi.unstubAllGlobals();
    return type;
  };
  assert.equal(pick("audio/mp4", "audio/webm;codecs=opus"), "audio/webm;codecs=opus");
  // Safari
  assert.equal(pick("audio/mp4"), "audio/mp4");
  assert.equal(pick(), "", "пусть браузер выберет сам");
});

test("файл больше предела не отправляется", async () => {
  const file = { name: "фильм.iso", size: 50 * 1024 * 1024 + 1 };
  await assert.rejects(files.prepareAttachment({ kind: "document", file }, () => {}), /больше 50 МБ/);
});

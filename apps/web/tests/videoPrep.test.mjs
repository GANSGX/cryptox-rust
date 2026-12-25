// Когда видео уходит как есть, а когда сжимается.
import assert from "node:assert/strict";
import { after, test } from "node:test";
import { loadModules } from "./modules.mjs";

const { load, close } = await loadModules();
after(close);
const { chooseVideoBitrate, isAnimation } = await load("modules/attachments/videoPrep.ts");

const MB = 1024 * 1024;
const LIMIT = 50 * MB;

test("небольшое видео не пережимается", () => {
  assert.equal(chooseVideoBitrate(5 * MB, 20, 1920), null);
});

test("тяжелое и очень крупное видео сжимается", () => {
  assert.ok(chooseVideoBitrate(130 * MB, 60, 1920) > 0);
  assert.ok(chooseVideoBitrate(5 * MB, 20, 3840) > 0);
});

test("сжатое видео помещается в предел размера", () => {
  for (const seconds of [10, 60, 180, 600]) {
    const bitrate = chooseVideoBitrate(400 * MB, seconds, 1920);
    const bytes = ((bitrate + 128_000) * seconds) / 8;
    assert.ok(bytes < LIMIT * 0.9, `${seconds} с`);
  }
});

test("гифкой считается только короткое и легкое видео без звука", () => {
  const info = { width: 1, height: 1, durationMs: 3000, posterJpeg: new Uint8Array(0) };
  assert.equal(isAnimation({ ...info, hasSound: false }, MB), true);
  assert.equal(isAnimation({ ...info, hasSound: true }, MB), false);
  assert.equal(isAnimation({ ...info, hasSound: false }, 11 * MB), false);
  assert.equal(isAnimation({ ...info, hasSound: false, durationMs: 61_000 }, MB), false);
});

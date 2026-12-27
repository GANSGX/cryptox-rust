// Маленький файл собеседника не должен распаковаться в гигабайты.
import assert from "node:assert/strict";
import { test } from "vitest";

const { isSafeThumb, readImageSize, safePhotoType } = await import(
  "../src/modules/attachments/imageSize.ts"
);

const text = (value) => Buffer.from(value, "latin1");
const big = (n) => Buffer.from([n >> 8, n & 255]);
const little = (n) => Buffer.from([n & 255, n >> 8]);

const png = (w, h) =>
  Buffer.concat([
    Buffer.from([0x89, 0x50, 0x4e, 0x47, 13, 10, 26, 10, 0, 0, 0, 13]),
    text("IHDR"),
    Buffer.from([0, 0]), big(w), Buffer.from([0, 0]), big(h),
  ]);
const segment = (marker, body) =>
  Buffer.concat([Buffer.from([0xff, marker]), big(body.length + 2), body]);
const frame = (w, h) => segment(0xc2, Buffer.concat([Buffer.from([8]), big(h), big(w), Buffer.alloc(9)]));
const jpeg = (w, h, ...before) => Buffer.concat([Buffer.from([0xff, 0xd8]), ...before, frame(w, h)]);
const gif = (w, h, frameW = w, frameH = h, left = 0) =>
  Buffer.concat([
    text("GIF89a"), little(w), little(h), Buffer.alloc(3),
    Buffer.from([0x2c]), little(left), little(0), little(frameW), little(frameH), Buffer.from([0, 2, 0, 0x3b]),
  ]);
const webp = (kind, body) =>
  Buffer.concat([text("RIFF"), Buffer.alloc(4), text("WEBP"), text(kind), Buffer.alloc(4), body]);
const vp8x = (w, h) =>
  webp("VP8X", Buffer.concat([Buffer.alloc(4), little(w - 1), Buffer.from([0]), little(h - 1), Buffer.from([0])]));
const vp8 = (w, h) => webp("VP8 ", Buffer.concat([Buffer.alloc(6), little(w), little(h)]));
const vp8l = (w, h) => {
  const packed = Buffer.alloc(5);
  packed[0] = 0x2f;
  packed.writeUInt32LE(((h - 1) << 14) | (w - 1), 1);
  return webp("VP8L", packed);
};

test("размер читается у всех видов картинок, которые отправляет приложение", () => {
  for (const [type, make] of [["png", png], ["jpeg", jpeg], ["gif", gif], ["webp", vp8x], ["webp", vp8], ["webp", vp8l]]) {
    assert.deepEqual(readImageSize(make(2560, 1440)), { type, width: 2560, height: 1440 });
    assert.equal(safePhotoType(make(2560, 1440)), `image/${type}`);
  }
});

test("огромная картинка не показывается", () => {
  assert.equal(safePhotoType(png(30_000, 30_000)), null);
  assert.equal(safePhotoType(jpeg(65_500, 65_500)), null);
  assert.equal(safePhotoType(vp8x(16_000, 16_000)), null);
  assert.equal(safePhotoType(gif(10, 10, 60_000, 60_000)), null, "кадр больше гифки");
  assert.equal(safePhotoType(gif(10, 10, 60_000, 60_000, 5_000)), null, "кадр со сдвигом");
});

test("настоящий размер JPEG нельзя спрятать за другим", () => {
  const note = segment(0xe1, frame(10, 10));
  assert.deepEqual(readImageSize(jpeg(3_000, 2_000, note, Buffer.from([0xff]))).width, 3_000);
  // Программы пропускают такие разделы, а длина за ними увела бы проверку к подделке
  for (const marker of [0x01, 0xd0, 0xd8]) {
    assert.equal(readImageSize(jpeg(60_000, 60_000, Buffer.from([0xff, marker]))), null);
  }
  assert.equal(readImageSize(jpeg(10, 10, Buffer.from([0xff, 0xe0, 0, 0]))), null);
  assert.equal(readImageSize(jpeg(10, 10, text("??"))), null);
});

test("то, что не картинка, не показывается", () => {
  const broken = [text("<html>"), Buffer.alloc(0), png(9, 9).subarray(0, 18), webp("ABCD", Buffer.alloc(20)), text("RIFF1234WAVEfmt ")];
  for (const bytes of broken) assert.equal(safePhotoType(bytes), null);
});

test("кадр для показа до загрузки бывает только маленьким JPEG", () => {
  assert.equal(isSafeThumb(jpeg(320, 180)), true);
  assert.equal(isSafeThumb(jpeg(20_000, 20_000)), false);
  assert.equal(isSafeThumb(png(40, 40)), false);
  assert.equal(isSafeThumb(new Uint8Array(0)), false);
});

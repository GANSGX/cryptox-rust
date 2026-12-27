// Место съёмки и другие скрытые данные не должны уходить вместе с картинкой.
import assert from "node:assert/strict";
import { test } from "vitest";

const { cleanImage } = await import("../src/modules/attachments/cleaning/imageMetadata.ts");

const SECRET = "GPS 55.7558 37.6173";
const text = (value) => Buffer.from(value, "latin1");
const hasSecret = (bytes) => Buffer.from(bytes).includes(SECRET);

const pngChunk = (type, data) => {
  const size = Buffer.alloc(4);
  size.writeUInt32BE(data.length);
  return Buffer.concat([size, text(type), data, Buffer.alloc(4)]);
};
const png = (...chunks) =>
  Buffer.concat([
    Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]),
    pngChunk("IHDR", Buffer.alloc(13)),
    ...chunks,
    pngChunk("IEND", Buffer.alloc(0)),
  ]);

test("из PNG пропадают подписи и EXIF, картинка остается", () => {
  const pixels = pngChunk("IDAT", text("pixels"));
  const dirty = png(
    pngChunk("eXIf", text(SECRET)),
    pngChunk("tEXt", text(SECRET)),
    pixels,
    pngChunk("iTXt", text(SECRET)),
  );
  // Данные после конца картинки тоже не нужны
  const clean = cleanImage(Buffer.concat([dirty, text(SECRET)]));
  assert.deepEqual(Buffer.from(clean.bytes), png(pixels));
  assert.equal(clean.isAnimated, false);
  assert.equal(clean.hadExif, true);
  assert.equal(cleanImage(png(pixels)).hadExif, false);
  assert.equal(cleanImage(png(pngChunk("acTL", Buffer.alloc(8)), pixels)).isAnimated, true);
});

test("в гифке остаются только кадры, задержки и повторы", () => {
  const blocks = (...parts) => Buffer.concat([...parts.map((p) => Buffer.concat([Buffer.from([p.length]), p])), Buffer.from([0])]);
  const extension = (label, ...parts) => Buffer.concat([Buffer.from([0x21, label]), blocks(...parts)]);
  const kept = [
    extension(0xff, text("NETSCAPE2.0"), Buffer.from([1, 0, 0])),
    extension(0xf9, Buffer.alloc(4)),
    Buffer.concat([Buffer.from([0x2c]), Buffer.alloc(9), Buffer.from([2]), blocks(text("px"))]),
  ];
  const head = Buffer.concat([text("GIF89a"), Buffer.alloc(7)]);
  const secrets = [0xfe, 0x01, 0x77].map((label) => extension(label, text(SECRET)));
  secrets.push(extension(0xff, text("XMP DataXMP"), text(SECRET)));
  const dirty = Buffer.concat([head, ...secrets, ...kept, Buffer.from([0x3b]), text(SECRET)]);
  assert.deepEqual(Buffer.from(cleanImage(dirty).bytes), Buffer.concat([head, ...kept, Buffer.from([0x3b])]));
});

const riffChunk = (type, data) => {
  const size = Buffer.alloc(4);
  size.writeUInt32LE(data.length);
  return Buffer.concat([text(type), size, data, Buffer.alloc(data.length % 2)]);
};
const webp = (...chunks) => {
  const body = Buffer.concat([text("WEBP"), ...chunks]);
  return Buffer.concat([riffChunk("RIFF", body)]);
};

test("из WebP пропадают EXIF и XMP вместе с их признаками", () => {
  const header = (flags) => riffChunk("VP8X", Buffer.from([flags, 0, 0, 0, 9, 0, 0, 9, 0, 0]));
  const frame = riffChunk("ANMF", text("frame"));
  const clean = cleanImage(
    webp(header(0x02 | 0x08 | 0x04), frame, riffChunk("EXIF", text(SECRET)), riffChunk("XMP ", text(SECRET))),
  );
  assert.deepEqual(Buffer.from(clean.bytes), webp(header(0x02), frame));
  assert.equal(clean.isAnimated, true);
});

test("из GIF пропадают комментарии и чужие расширения, повтор остается", () => {
  const blocks = (value) => Buffer.concat([Buffer.from([value.length]), text(value), Buffer.from([0])]);
  const app = (name, value) =>
    Buffer.concat([Buffer.from([0x21, 0xff, 11]), text(name), blocks(value)]);
  const head = Buffer.concat([text("GIF89a"), Buffer.from([1, 0, 1, 0, 0x80, 0, 0]), Buffer.alloc(6)]);
  const loop = app("NETSCAPE2.0", "\x01\x00\x00");
  const frame = Buffer.concat([
    Buffer.from([0x2c, 0, 0, 0, 0, 1, 0, 1, 0, 0, 2]),
    blocks("px"),
  ]);
  const end = Buffer.from([0x3b]);
  const comment = Buffer.concat([Buffer.from([0x21, 0xfe]), blocks(SECRET)]);
  const dirty = Buffer.concat([head, loop, comment, app("XMP DataXMP", SECRET), frame, frame, end]);
  const clean = cleanImage(dirty);
  assert.deepEqual(Buffer.from(clean.bytes), Buffer.concat([head, loop, frame, frame, end]));
  assert.equal(clean.isAnimated, true);
  assert.equal(hasSecret(clean.bytes), false);
});

test("поврежденная картинка не проходит без обработки", () => {
  const whole = png(pngChunk("IDAT", text("pixels")));
  assert.equal(cleanImage(whole.subarray(0, whole.length - 5)), null);
  assert.equal(cleanImage(text("GIF89a")), null);
  assert.equal(cleanImage(Buffer.from([0xff, 0xd8, 0xff])), null);
  assert.equal(cleanImage(Buffer.alloc(0)), null);
});

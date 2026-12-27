// Когда видео уходит как есть, а когда сжимается.
import assert from "node:assert/strict";
import {
  BufferTarget,
  EncodedAudioPacketSource,
  EncodedPacket,
  EncodedVideoPacketSource,
  MkvOutputFormat,
  MovOutputFormat,
  Mp4OutputFormat,
  OggOutputFormat,
  Output,
  WavOutputFormat,
  WebMOutputFormat,
} from "mediabunny";
import { test } from "vitest";

const { chooseVideoBitrate, inspectVideo, isAnimation, prepareVideo } = await import(
  "../src/modules/attachments/videoPrep.ts"
);
const { cleanMedia } = await import("../src/modules/attachments/cleaning/mediaMetadata.ts");

const { eraseMp4Times } = await import("../src/modules/shared/mp4Times.ts");

const SECRET = "+55.7539+037.6208/";
/** Один кадр H.264: длина и сами данные. */
const FRAME = new Uint8Array([0, 0, 0, 6, 0x65, 11, 22, 33, 44, 55]);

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

/** Ролик с телефона: формат, который здесь не показать, и место съёмки в описании. */
async function phoneVideo(format) {
  const output = new Output({ format, target: new BufferTarget() });
  const source = new EncodedVideoPacketSource("avc");
  output.addVideoTrack(source);
  output.setMetadataTags({ comment: SECRET, title: SECRET });
  await output.start();
  const decoderConfig = {
    codec: "avc1.42001f",
    codedWidth: 64,
    codedHeight: 64,
    description: new Uint8Array([1, 0x42, 0, 0x1f, 0xff, 0xe1, 0, 4, 0x67, 0x42, 0, 0x1f, 1, 0, 2, 0x68, 0xce]),
  };
  for (let frame = 0; frame < 3; frame += 1) {
    const packet = new EncodedPacket(FRAME, "key", frame / 10, 0.1);
    await source.add(packet, { decoderConfig });
  }
  await output.finalize();
  return Buffer.from(output.target.buffer);
}

/** Запись экрана: в названии звуковой дорожки программа пишет микрофон хозяина. */
async function namedTracks(format) {
  const output = new Output({ format, target: new BufferTarget() });
  const source = new EncodedAudioPacketSource("opus");
  const video = new EncodedVideoPacketSource("vp8");
  output.addVideoTrack(video, { name: `Камера ${SECRET}` });
  output.addAudioTrack(source, { name: `Микрофон ${SECRET}` });
  await output.start();
  const sound = { codec: "opus", numberOfChannels: 1, sampleRate: 48_000 };
  const picture = { codec: "vp8", codedWidth: 64, codedHeight: 64 };
  for (let n = 0; n < 3; n += 1) {
    await video.add(new EncodedPacket(FRAME, "key", n / 10, 0.1), { decoderConfig: picture });
    await source.add(new EncodedPacket(FRAME, "key", n / 10, 0.1), { decoderConfig: sound });
  }
  await output.finalize();
  return Buffer.from(output.target.buffer);
}

test("названия дорожек не уходят вместе с видео", async () => {
  for (const [name, format] of [
    ["screen.mkv", new MkvOutputFormat()],
    ["screen.webm", new WebMOutputFormat()],
    ["screen.mp4", new Mp4OutputFormat()],
  ]) {
    const original = await namedTracks(format);
    assert.ok(original.includes(SECRET), name);
    const bytes = Buffer.from(await cleanMedia(original));
    assert.equal(bytes.includes(SECRET), false, name);
    assert.ok(bytes.includes(Buffer.from(FRAME)), "картинка и звук на месте");
  }
});

test("из видео, которое браузер не показывает, пропадает место съёмки, но не картинка", async () => {
  for (const [name, format] of [
    ["IMG_2.MOV", new MovOutputFormat()],
    ["clip.mp4", new Mp4OutputFormat()],
  ]) {
    const original = await phoneVideo(format);
    assert.ok(original.includes(SECRET), name);
    const bytes = Buffer.from(await cleanMedia(original));
    assert.equal(bytes.includes(SECRET), false, name);
    assert.equal(bytes.toString("latin1").split(Buffer.from(FRAME).toString("latin1")).length, 4);
  }
});

test("то, что не разобрать, честно не пересобирается", async () => {
  assert.equal(await cleanMedia(Buffer.from("мусор")), null);
  assert.equal((await inspectVideo(new File(["мусор"], "a.mp4"))).status, "unsupported");
  await assert.rejects(prepareVideo(new File(["мусор"], "a.mp4"), () => {}));
});

/** Звук с автором и временем записи. */
async function namedSound(format, codec) {
  const output = new Output({ format, target: new BufferTarget() });
  const source = new EncodedAudioPacketSource(codec);
  output.addAudioTrack(source);
  output.setMetadataTags({ artist: SECRET, comment: SECRET, date: new Date() });
  await output.start();
  const decoderConfig = { codec, numberOfChannels: 1, sampleRate: 48_000 };
  if (codec === "opus") decoderConfig.description = Uint8Array.of(...Buffer.from("OpusHead"), 1, 1, 0, 0, 0x80, 0xbb, 0, 0, 0, 0, 0);
  for (let n = 0; n < 3; n += 1) {
    await source.add(new EncodedPacket(FRAME, "key", n / 10, 0.1), { decoderConfig });
  }
  await output.finalize();
  return Buffer.from(output.target.buffer);
}

test("из звука пропадают автор и дата, а сам звук остаётся", async () => {
  for (const [name, format, codec] of [
    ["голос.ogg", new OggOutputFormat(), "opus"],
    ["запись.wav", new WavOutputFormat(), "pcm-s16"],
  ]) {
    const original = await namedSound(format, codec);
    assert.ok(original.includes(SECRET), name);
    const bytes = Buffer.from(await cleanMedia(original));
    assert.equal(bytes.includes(SECRET), false, name);
    assert.ok(bytes.includes(Buffer.from(FRAME)), name);
  }
});

/** Время создания из каждой части MP4 и из заголовка MKV: сами байты даты. */
function dates(bytes) {
  const found = [];
  for (const type of ["mvhd", "tkhd", "mdhd"]) {
    for (let at = 0; (at = bytes.indexOf(type, at)) >= 0; at += 4) {
      const isLong = bytes[at + 4] === 1;
      found.push(bytes.subarray(at + 8, at + (isLong ? 24 : 16)));
    }
  }
  const mkv = bytes.indexOf(Buffer.from([0x44, 0x61, 0x88]));
  return mkv < 0 ? found : [...found, bytes.subarray(mkv + 3, mkv + 11)];
}
const isErased = (date) => date.every((byte) => byte === 0);

test("в очищенном видео нет ни времени съёмки, ни времени отправки", async () => {
  for (const [name, original] of [
    ["mov", await phoneVideo(new MovOutputFormat())],
    ["mp4", await phoneVideo(new Mp4OutputFormat())],
    ["mkv", await namedTracks(new MkvOutputFormat())],
    ["webm", await namedTracks(new WebMOutputFormat())],
  ]) {
    assert.ok(dates(original).some((date) => !isErased(date)), `${name}: дата была`);
    const clean = dates(Buffer.from(await cleanMedia(original)));
    assert.ok(clean.every(isErased), name);
  }
});

test("из записи голоса в MP4 время стирается на месте, без пересборки", async () => {
  const original = await phoneVideo(new Mp4OutputFormat({ fastStart: "in-memory" }));
  const erased = Buffer.from(original);
  eraseMp4Times(erased);
  assert.ok(dates(original).length >= 3 && !dates(original).every(isErased));
  assert.ok(dates(erased).every(isErased));
  assert.equal(erased.length, original.length);
  const changed = original.filter((byte, i) => byte !== erased[i]).length;
  assert.ok(changed <= dates(original).length * 16, "остальное не тронуто");
  const webm = await namedTracks(new WebMOutputFormat());
  const same = Buffer.from(webm);
  eraseMp4Times(same);
  assert.ok(same.equals(webm));
});

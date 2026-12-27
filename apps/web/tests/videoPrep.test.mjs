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
  Output,
  WebMOutputFormat,
} from "mediabunny";
import { test } from "vitest";

const { chooseVideoBitrate, cleanUnplayableVideo, inspectVideo, isAnimation, prepareVideo } =
  await import("../src/modules/attachments/videoPrep.ts");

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
    const clean = await cleanUnplayableVideo(new File([original], name));
    const bytes = Buffer.from(await clean.arrayBuffer());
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
    const clean = await cleanUnplayableVideo(new File([original], name));
    const bytes = Buffer.from(await clean.arrayBuffer());
    assert.equal(bytes.includes(SECRET), false, name);
    assert.equal(bytes.toString("latin1").split(Buffer.from(FRAME).toString("latin1")).length, 4);
    assert.equal(clean.name, name);
  }
});

test("то, что не разобрать, честно не пересобирается", async () => {
  assert.equal(await cleanUnplayableVideo(new File(["мусор"], "a.mp4")), null);
  assert.equal((await inspectVideo(new File(["мусор"], "a.mp4"))).status, "unsupported");
  await assert.rejects(prepareVideo(new File(["мусор"], "a.mp4"), () => {}));
});

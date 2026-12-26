// Размер файла называет собеседник, поэтому верить ему на слово нельзя.
import assert from "node:assert/strict";
import { beforeEach, test, vi } from "vitest";

let requests = 0;
/** Сколько байт в каждой части на сервере. */
let partSize = 0;

vi.mock("../src/lib/e2ee/secureSession.ts", () => ({
  currentSession: () => ({
    crypto: { open_media_chunk: (_key, _id, _index, sealed) => sealed },
    callReliably: async ({ limit }) => {
      requests += 1;
      return { media_chunks: Array.from({ length: limit }, () => new Uint8Array(partSize)) };
    },
  }),
}));

const { ATTACHMENT_MAX_BYTES, downloadMedia } = await import("../src/lib/e2ee/media.ts");

const download = (totalBytes, totalChunks) =>
  downloadMedia(
    { mediaId: "00".repeat(16), mediaKey: new Uint8Array(32), peer: "boris", messageId: "m", totalBytes, totalChunks },
    () => undefined,
  );

beforeEach(() => {
  requests = 0;
  partSize = 130_000;
});

test("честный файл скачивается целиком", async () => {
  assert.equal((await download(130_000 * 20, 20)).length, 20);
  partSize = 32_000;
  assert.equal((await download(32_000 * 3, 3)).length, 3, "голосовое из маленьких частей");
  partSize = 5;
  assert.equal((await download(5, 1)).length, 1);
});

test("заявленное сверх предела не скачивается вовсе", async () => {
  await assert.rejects(download(ATTACHMENT_MAX_BYTES + 1, 400), /не соответствует/);
  await assert.rejects(download(1_000, 400), /не соответствует/);
  assert.equal(requests, 0);
});

test("файл тяжелее заявленного обрывается на первой же лишней порции", async () => {
  await assert.rejects(download(32_000 * 300, 300), /не соответствует/);
  assert.ok(requests < 6, `запросов: ${requests}`);
});

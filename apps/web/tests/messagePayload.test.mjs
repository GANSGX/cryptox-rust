// Что собеседник может подсунуть внутри сообщения.
import assert from "node:assert/strict";
import { after, test } from "node:test";
import { loadModules } from "./modules.mjs";

const { load, close } = await loadModules();
after(close);
const { decodePayload, encodePayload } = await load("lib/e2ee/messagePayload.ts");

const received = (file) => {
  const content = { decrypted_text: "", attachment_media_id: "ab".repeat(16), ...file };
  return decodePayload(encodePayload(content, new Uint8Array(0))).content;
};

test("имя файла не может притвориться другим", () => {
  const name = (raw) => received({ attachment_file_name: raw }).attachment_file_name;
  assert.equal(name("photo\u202Egpj.exe"), "photogpj.exe");
  assert.equal(name("a\u200Bb\n\u2066c.txt"), "abc.txt");
  assert.equal(name("Отчёт за май (2).pdf"), "Отчёт за май (2).pdf");
  assert.equal(name("я".repeat(400)).length, 255);
});

test("опасный тип файла заменяется безопасным", () => {
  const mime = (raw) =>
    received({ attachment_kind: "photo", attachment_mime_type: raw }).attachment_mime_type;
  assert.equal(mime("image/png"), "image/png");
  assert.equal(mime("image/svg+xml"), "application/octet-stream");
  assert.equal(mime("text/html"), "application/octet-stream");
});

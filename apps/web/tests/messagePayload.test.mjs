// Что собеседник может подсунуть внутри сообщения.
import assert from "node:assert/strict";
import { test } from "vitest";

const { decodePayload, encodePayload } = await import("../src/lib/e2ee/messagePayload.ts");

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

test("фото и видео называет приложение, а не собеседник", () => {
  const name = (kind, mime) =>
    received({ attachment_kind: kind, attachment_mime_type: mime, attachment_file_name: "photo.html" })
      .attachment_file_name;
  assert.equal(name("photo", "image/png"), "photo.png");
  assert.equal(name("photo", "text/html"), "photo.jpg");
  assert.equal(name("video", "video/mp4"), "video.mp4");
  assert.equal(name("animation", "video/mp4"), "video.mp4");
  assert.equal(name("document", "text/html"), "photo.html", "у документа имя настоящее");
});

test("опасный тип файла заменяется безопасным", () => {
  const mime = (raw) =>
    received({ attachment_kind: "photo", attachment_mime_type: raw }).attachment_mime_type;
  assert.equal(mime("image/png"), "image/png");
  assert.equal(mime("image/svg+xml"), "application/octet-stream");
  assert.equal(mime("text/html"), "application/octet-stream");
});

test("вид вложения и тип файла должны подходить друг другу", () => {
  const pair = (kind, mime) => {
    const got = received({ attachment_kind: kind, attachment_mime_type: mime });
    return [got.attachment_kind, got.attachment_mime_type];
  };
  assert.deepEqual(pair("video", "video/mp4"), ["video", "video/mp4"]);
  assert.deepEqual(pair("animation", "video/mp4"), ["animation", "video/mp4"]);
  assert.deepEqual(pair("video", "text/html"), ["video", "application/octet-stream"]);
  assert.deepEqual(pair("document", "video/mp4"), ["document", "application/octet-stream"]);
  assert.deepEqual(pair("script", "text/html"), ["document", "application/octet-stream"]);
});

test("имя автора пересланного сообщения не может сломать ленту", () => {
  const author = (raw) => received({ forwarded_from: raw }).forwarded_from;
  assert.equal(author("Анна Петрова"), "Анна Петрова");
  assert.equal(author("Анна\u202E\n\u200B"), "Анна");
  assert.equal(author("я".repeat(400)).length, 64);
  assert.equal(author(undefined), "");
});

test("слишком длинное сообщение не отправляется", () => {
  const encode = (length) => encodePayload({ decrypted_text: "a".repeat(length) }, new Uint8Array(0));
  assert.ok(encode(50_000).length > 50_000);
  assert.throws(() => encode(70_000), /слишком длинное/);
});

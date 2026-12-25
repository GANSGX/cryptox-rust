// Лента чата, когда свежие страницы накладываются на уже показанные.
import assert from "node:assert/strict";
import { test } from "vitest";

const { mergeFreshPages, prependOlder, createPendingMessage } = await import(
  "../src/modules/messaging/messageList.ts"
);

const message = (message_id, sender_username = "anna", extra = {}) => ({
  message_id,
  sender_username,
  decrypted_text: `текст ${message_id}`,
  is_read_by_peer: false,
  envelope: new Uint8Array([1]),
  ...extra,
});
const ids = (list) => list.map((m) => m.message_id);
const merge = (shown, messages, olderCursor = "", confirmed = []) =>
  mergeFreshPages(shown, { messages, olderCursor }, "anna", new Set(confirmed));

test("прочитано новое, значит прочитано и всё старое", () => {
  const shown = [message("a1"), message("a2", "boris"), message("a3")];
  const fresh = [message("a3", "anna", { is_read_by_peer: true })];
  const { messages, keptOlder } = merge(shown, fresh, "a3");
  assert.ok(keptOlder);
  assert.deepEqual(messages.map((m) => m.is_read_by_peer), [true, false, true]);
});

test("если за обрыв пришло больше страницы, старая часть не склеивается с дырой", () => {
  const { messages, keptOlder } = merge([message("a1"), message("a2")], [message("a8"), message("a9")], "a8");
  assert.deepEqual(ids(messages), ["a8", "a9"]);
  assert.ok(!keptOlder);
});

test("удалённое на сервере исчезает, неизменное не перерисовывается", () => {
  const [first, second, third] = [message("a1"), message("a2"), message("a3")];
  const { messages } = merge([first, second, third], [message("a1"), message("a3", "anna", { decrypted_text: "правка" })]);
  assert.deepEqual(ids(messages), ["a1", "a3"]);
  assert.equal(messages[0], first);
  assert.equal(messages[1].decrypted_text, "правка");
});

test("отправляемое остаётся, пока не придёт своё подтверждение, и не двоится", () => {
  const pending = () => createPendingMessage("anna", null, { decrypted_text: "да" });
  const [one, two] = [pending(), pending()];
  const arrived = message("a5", "anna", { decrypted_text: "да" });
  // Два одинаковых «да»: пришло одно, второе ещё в пути
  const { messages } = merge([one, two], [arrived]);
  assert.equal(messages.length, 2);
  assert.equal(messages[0].message_id, "a5");
  assert.deepEqual(ids(merge([one], [], "", [one.message_id]).messages), []);
  // Такое же «да» от собеседника своё не подтверждает
  assert.equal(merge([one], [message("a6", "boris", { decrypted_text: "да" })]).messages.length, 2);
});

test("догруженная страница не повторяет показанное", () => {
  const list = prependOlder([message("a2"), message("a3")], [message("a1"), message("a2")]);
  assert.deepEqual(ids(list), ["a1", "a2", "a3"]);
});

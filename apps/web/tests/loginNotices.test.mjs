// Служебный чат: что считать непрочитанным, где он стоит в списке и что в нём написано.
import assert from "node:assert/strict";
import { beforeEach, test, vi } from "vitest";

const { countUnread, noticeHint, noticeId, serviceChat } = await import(
  "../src/modules/notices/loginNotices.ts"
);
const { addSeen, readSeen } = await import("../src/modules/notices/seenLogins.ts");
const { insertServiceChat } = await import("../src/modules/messaging/chatOrder.ts");
const { LoginState } = await import("../src/lib/proto/wireTypes.ts");

const notice = (id, known = {}) => ({
  id: new Uint8Array([id, 200]),
  name: "Chrome 143, Android 16",
  created_ms: id * 1_000,
  state: LoginState.Open,
  is_own: false,
  can_end: false,
  can_confirm: false,
  ...known,
});

beforeEach(() => {
  const saved = new Map();
  vi.stubGlobal("localStorage", {
    getItem: (key) => saved.get(key) ?? null,
    setItem: (key, value) => saved.set(key, value),
  });
});

test("непрочитанным считается чужой вход без ответа, даже если устройство уже вышло", () => {
  const notices = [
    notice(1),
    notice(2, { state: LoginState.Left }),
    notice(3, { state: LoginState.Confirmed }),
    notice(4, { state: LoginState.Ended }),
    notice(5, { is_own: true }),
  ];
  assert.equal(countUnread(notices, []), 2);
  assert.equal(countUnread(notices, [noticeId(notices[0])]), 1);
});

test("увиденное помнит устройство, а испорченная запись не мешает", () => {
  const seen = addSeen(readSeen(), ["a", "b"]);
  assert.equal(addSeen(seen, ["a"]), seen);
  assert.deepEqual(readSeen(), ["a", "b"]);
  const many = Array.from({ length: 250 }, (_, index) => `n${index}`);
  assert.equal(addSeen(seen, many).length, 200);
  assert.equal(readSeen().at(-1), "n249");
  for (const broken of ["{", "{}", "null"]) {
    localStorage.setItem("cryptox_seen_logins", broken);
    assert.deepEqual(readSeen(), []);
  }
  vi.stubGlobal("localStorage", undefined);
  assert.deepEqual(readSeen(), []);
  assert.deepEqual(addSeen([], ["a"]), ["a"]);
});

test("служебный чат стоит по времени и появляется с первым входом", () => {
  assert.equal(serviceChat([], 0), null);
  const service = serviceChat([notice(1), notice(5)], 1);
  assert.equal(service.timeMs, 5_000);
  assert.equal(service.chat.unread_count, 1);
  const chat = (username, ms) => ({ username, last_message: ms && { timestamp_ms: ms } });
  const names = (chats, pinned) =>
    insertServiceChat(chats, service, pinned).map(({ username }) => username);
  const chats = [chat("pinned", 1_000), chat("new", 9_000), chat("old", 2_000), chat("empty")];
  assert.deepEqual(names(chats, ["pinned"]), ["pinned", "new", "#cryptox", "old", "empty"]);
  assert.deepEqual(names([chat("new", 9_000)], []), ["new", "#cryptox"]);
  assert.deepEqual(names([], []), ["#cryptox"]);
});

test("пояснение говорит, что делать", () => {
  const hint = (known) => noticeHint(notice(1, known));
  assert.match(hint({ can_end: true }), /завершите вход и смените пароль/);
  assert.match(hint({}), /с устройства, на котором вы вошли раньше/);
  assert.match(hint({ is_own: true }), /Это устройство/);
  assert.match(hint({ state: LoginState.Confirmed }), /это были вы/);
  assert.match(hint({ state: LoginState.Ended }), /Вход завершён/);
  assert.match(hint({ state: LoginState.Left }), /уже вышло/);
});

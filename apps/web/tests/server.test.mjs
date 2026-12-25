// Ответы, которых приложение не ждёт: от прокси, со сбоем, с мусором внутри.
import assert from "node:assert/strict";
import { afterEach, test, vi } from "vitest";

const { callClientWireProtobuf, SESSION_EXPIRED_EVENT } = await import("../src/lib/protoWire.ts");
const { ClientWireOp } = await import("../src/lib/proto/wireTypes.ts");
const { decodeWsProtoEvent, encodeWsProtoEvent } = await import("../src/lib/proto/wireCodec.ts");

afterEach(() => vi.unstubAllGlobals());

const answer = (body, status, type = "text/html") =>
  vi.stubGlobal("fetch", async () => new Response(body, { status, headers: { "content-type": type } }));
const ask = () => callClientWireProtobuf({ op: ClientWireOp.CheckUsername, caller_username: "anna" });

test("страница прокси вместо ответа: сбой сервера повторяют, отказ нет", async () => {
  answer("<h1>Bad gateway</h1>", 502);
  const broken = await ask();
  assert.deepEqual([broken.ok, broken.is_offline], [false, true]);
  answer("too large", 413, "text/plain");
  const refused = await ask();
  assert.deepEqual([refused.ok, refused.is_offline], [false, false]);
  assert.match(refused.error_message, /413/);
});

test("мусор вместо ответа считается обрывом связи, а не успехом", async () => {
  answer(new Uint8Array([0xff, 0xff, 0xff]), 200, "application/x-protobuf");
  const resp = await ask();
  assert.deepEqual([resp.ok, resp.is_offline], [false, true]);
});

test("закрытый сеанс замечается на любом запросе", async () => {
  let expired = 0;
  const note = () => (expired += 1);
  window.addEventListener(SESSION_EXPIRED_EVENT, note);
  answer("", 200);
  await ask();
  assert.equal(expired, 0);
  answer("", 401);
  await ask();
  assert.equal(expired, 1);
  window.removeEventListener(SESSION_EXPIRED_EVENT, note);
});

test("испорченное живое событие пропускается", () => {
  const bytes = encodeWsProtoEvent({ event_type: "typing", sender: "anna" });
  assert.equal(decodeWsProtoEvent(bytes.slice().buffer).sender, "anna");
  assert.equal(decodeWsProtoEvent(new Uint8Array([0xff, 0xff, 0xff]).buffer), null);
});

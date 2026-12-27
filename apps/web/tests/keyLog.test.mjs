// Сервер врёт о журнале ключей или молчит. Писать в таком чате нельзя.
import assert from "node:assert/strict";
import { onTestFinished, test, vi } from "vitest";

const { KeyLogGuard, KEYS_CHANGED_EVENT } = await import("../src/lib/e2ee/keyLog.ts");
const { ClientError, KeysChangedError } = await import("../src/lib/errors.ts");
const { ClientWireOp } = await import("../src/lib/protoWire.ts");

const LogVerdict = { Honest: 0, WrongKeys: 1, Forked: 2 };
const VIEW = new Uint8Array([7]);
const NOTHING = new Uint8Array(0);
const OWN_KEYS = new Uint8Array([4, 2]);

/** Сам журнал написан на Rust и проверен там. Здесь важно, что делают с его ответами. */
function guardWith(answers = {}) {
  const say = { peer: 0, owner: 0, compare: 0, size: 1, audit: () => NOTHING, isDown: false, ...answers };
  const asked = [];
  class KeyLog {
    view = () => VIEW;
    known = () => NOTHING;
    memory = () => NOTHING;
    generation = () => 3;
    size = () => say.size;
    needs_comparison = (view) => view.length > 0;
    check_peer = () => say.peer;
    check_owner = () => say.owner;
    compare = () => say.compare;
    audit = (epoch) => say.audit(epoch);
    absorb(memory) {
      if (memory[0] === 0) throw new Error("испорчено");
      return memory;
    }
    free() {}
  }
  const owner = {
    username: "anna",
    account: { key_chain: () => OWN_KEYS },
    crypto: { KeyLog, LogVerdict, log_view_size: () => 5 },
    call: async (req) => {
      asked.push(req);
      if (say.isDown) throw new ClientError("нет связи", true);
      return { public_keys: VIEW, key_log: NOTHING, key_log_audit: NOTHING };
    },
  };
  const guard = new KeyLogGuard(owner, () => {});
  onTestFinished(() => guard.close());
  return { guard, say, asked };
}
const refuses = (guard, peer) => assert.throws(() => guard.assertUsable(peer), KeysChangedError);

test("чужие ключи закрывают чат с этим человеком, остальные чаты живут", async () => {
  let events = 0;
  const count = () => (events += 1);
  window.addEventListener(KEYS_CHANGED_EVENT, count);
  onTestFinished(() => window.removeEventListener(KEYS_CHANGED_EVENT, count));
  const { guard } = guardWith({ peer: LogVerdict.WrongKeys });
  await assert.rejects(guard.confirm("boris"), KeysChangedError);
  refuses(guard, "boris");
  await assert.rejects(guard.settle("boris"), KeysChangedError);
  guard.assertUsable("vera");
  assert.equal(events, 1);
});

test("поддельный журнал закрывает все чаты", async () => {
  const { guard } = guardWith({ peer: LogVerdict.Forked });
  await assert.rejects(guard.confirm("boris"), KeysChangedError);
  refuses(guard, "vera");
});

test("подмена собственных ключей закрывает все чаты", async () => {
  const { guard } = guardWith({ owner: LogVerdict.WrongKeys });
  guard.watch();
  await assert.rejects(guard.settle("boris"), KeysChangedError);
  refuses(guard, "vera");
});

test("для чата с собой ключи берутся с устройства, а запись о себе проверяется строго", async () => {
  const honest = guardWith({ peer: LogVerdict.WrongKeys });
  assert.deepEqual(await honest.guard.confirm("anna"), { keys: OWN_KEYS, generation: 3 });
  const { guard } = guardWith({ owner: LogVerdict.WrongKeys });
  await assert.rejects(guard.confirm("anna"), KeysChangedError);
  refuses(guard, "boris");
});

test("собеседник видел другой журнал: закрывается только чат с ним", async () => {
  const { guard, asked } = guardWith({ compare: LogVerdict.Forked });
  guard.comparePeer("boris", VIEW);
  await assert.rejects(guard.settle("boris"), KeysChangedError);
  guard.assertUsable("vera");
  // Повторно то же самое не сверяется
  const before = asked.length;
  guard.comparePeer("boris", VIEW);
  guard.comparePeer("vera", NOTHING);
  assert.equal(asked.length, before);
});

test("другое своё устройство видело другой журнал или память испорчена: закрывается всё", async () => {
  const forked = guardWith({ compare: LogVerdict.Forked });
  await forked.guard.absorb(VIEW);
  forked.guard.watch();
  await assert.rejects(forked.guard.settle("boris"), KeysChangedError);
  refuses(forked.guard, "vera");

  const broken = guardWith();
  await broken.guard.absorb(NOTHING);
  broken.guard.assertUsable("boris");
  await broken.guard.absorb(new Uint8Array([0]));
  refuses(broken.guard, "boris");
});

test("неверное доказательство в случайном месте журнала закрывает всё", async () => {
  const refuse = () => {
    throw new Error("не сходится");
  };
  for (const answers of [{ audit: refuse }, { audit: () => VIEW, compare: LogVerdict.Forked }]) {
    const { guard, asked } = guardWith({ size: 10, ...answers });
    guard.watch();
    await assert.rejects(guard.settle("boris"), KeysChangedError);
    refuses(guard, "vera");
    const audit = asked.find((req) => req.op === ClientWireOp.AuditKeyLog);
    assert.ok(audit.log_epoch >= 0 && audit.log_epoch < 9);
  }
});

test("пока сервер молчит, писать нельзя, а после ответа можно", async () => {
  vi.useFakeTimers();
  onTestFinished(() => void vi.useRealTimers());
  const { guard, say } = guardWith({ isDown: true });
  guard.watch();
  const sending = assert.rejects(guard.settle("boris"), (err) => err instanceof ClientError && err.isOffline);
  await vi.advanceTimersByTimeAsync(3_000);
  await sending;
  say.isDown = false;
  await guard.settle("boris");
});

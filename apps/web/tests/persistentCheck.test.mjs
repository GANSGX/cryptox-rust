// Проверка ключей не должна забываться, если сервер на неё молчит.
import assert from "node:assert/strict";
import { afterEach, beforeEach, test, vi } from "vitest";

const { PersistentCheck } = await import("../src/lib/e2ee/persistentCheck.ts");
const { ClientError, KeysChangedError } = await import("../src/lib/errors.ts");

beforeEach(() => void vi.useFakeTimers());
afterEach(() => vi.useRealTimers());

/** `answers`: что случится с каждой попыткой. После них сервер отвечает. */
function checkWith(answers) {
  const seen = { attempts: 0, done: 0 };
  const check = new PersistentCheck(
    async () => {
      const failure = answers[seen.attempts];
      seen.attempts += 1;
      if (failure) throw failure;
    },
    () => (seen.done += 1),
  );
  return { check, seen };
}
const silence = () => new ClientError("нет связи", true);

test("в фоне повторяется с растущими паузами, пока сервер не ответит", async () => {
  const { check, seen } = checkWith(Array.from({ length: 6 }, silence));
  check.start();
  await vi.advanceTimersByTimeAsync(4_999);
  assert.equal(seen.attempts, 1);
  await vi.advanceTimersByTimeAsync(1);
  assert.equal(seen.attempts, 2);
  await vi.advanceTimersByTimeAsync(30_000 + 120_000 + 600_000 + 600_000 + 600_000);
  assert.deepEqual(seen, { attempts: 7, done: 1 });
  await vi.advanceTimersByTimeAsync(3_600_000);
  assert.equal(seen.attempts, 7);
});

test("перед отправкой пробует трижды и честно говорит, что ответа нет", async () => {
  const { check, seen } = checkWith([silence(), silence(), silence()]);
  const settled = check.settle();
  await vi.advanceTimersByTimeAsync(2_000);
  assert.equal(await settled, false);
  assert.deepEqual(seen, { attempts: 3, done: 0 });
  assert.equal(await check.settle(), true);
});

test("подмена ключей: это ответ, повторять нечего", async () => {
  const { check, seen } = checkWith([new KeysChangedError("boris")]);
  assert.equal(await check.settle(), true);
  assert.deepEqual(seen, { attempts: 1, done: 1 });
});

test("одновременные вызовы ждут одну попытку, а после остановки попыток нет", async () => {
  const { check, seen } = checkWith([]);
  check.start();
  await Promise.all([check.settle(), check.settle()]);
  assert.equal(seen.attempts, 1);

  const stopped = checkWith([silence()]);
  stopped.check.start();
  stopped.check.stop();
  await vi.advanceTimersByTimeAsync(3_600_000);
  assert.deepEqual(stopped.seen, { attempts: 1, done: 0 });
});

// Запомненные ключи собеседников против сервера, который хочет их подменить.
import assert from "node:assert/strict";
import { onTestFinished, test, vi } from "vitest";

const { PeerPins } = await import("../src/lib/e2ee/peerPins.ts");
const { ClientError, KeysChangedError } = await import("../src/lib/errors.ts");
const { PRIVATE_DATA_SCHEMA } = await import("../src/lib/proto/payloadSchema.ts");
const { decodeMessage, encodeMessage } = await import("../src/lib/proto/protoTable.ts");

const NOTHING = new Uint8Array(0);
/** Цепочка ключей одного человека: по байту на версию, последний действующий. */
const real = new Uint8Array([1]);
const rotated = new Uint8Array([1, 2]);
const fake = new Uint8Array([9]);

class PeerIdentity {
  constructor(chain) {
    this.chain = chain;
  }
  username = () => "boris";
  fingerprint = () => this.chain.slice(-1);
  version = () => this.chain.length;
  knows = (print) => this.chain.includes(print[0]);
  free() {}
}

/** Устройство Анны. `server` можно менять по ходу: что лежит в облаке и что говорит журнал. */
function device(server) {
  const blocked = new Set();
  const checks = [];
  let confirmations = 0;
  const pins = new PeerPins({
    crypto: { PeerIdentity },
    account: {
      seal_private_data: (_version, data) => new Uint8Array([1, ...data]),
      open_private_data: (blob) => {
        // Первый байт: чем заперто. Прежние ключи аккаунта не подходят
        if (blob[0] !== 1) throw new Error("не открывается");
        return { version: 1, data: blob.slice(1), free() {} };
      },
      first_private_version: () => 1,
    },
    log: {
      generation: () => server.generation,
      memory: () => NOTHING,
      absorb: async () => {},
      block: (name) => blocked.add(name),
      pursueKeys: (work) => checks.push(work()),
      confirm: async () => {
        confirmations += 1;
        if (server.isDown) throw new ClientError("нет связи", true);
        return { keys: server.logged, generation: server.generation };
      },
    },
    call: async (req) => {
      if (req.private_data) {
        server.cloud = req.private_data;
        await server.onStore?.();
        server.isStored = true;
      }
      return { private_data: server.cloud };
    },
    callReliably: async () => {
      server.loads = (server.loads ?? 0) + 1;
      return { private_data: server.cloud };
    },
    keepLocally: async (data) => {
      server.local = data;
    },
  });
  onTestFinished(() => pins.close());
  return { pins, blocked, settled: () => Promise.all(checks), confirmations: () => confirmations };
}

const cloudWith = (pin, seal = 1) => {
  const saved = { username: "boris", version: 1, generation: 1, unverified: [], ...pin };
  return new Uint8Array([seal, ...encodeMessage(PRIVATE_DATA_SCHEMA, { pins: [saved] })]);
};
const emptyCloud = () => new Uint8Array([1]);

test("известные ключи не проверяются лишний раз, а замену подтверждает журнал", async () => {
  const server = { cloud: emptyCloud(), generation: 1, logged: real };
  const anna = device(server);
  await anna.pins.load(NOTHING);
  assert.equal(await anna.pins.trust("boris", real), real);
  await anna.pins.trust("boris", real);
  await anna.pins.settle("boris");
  assert.equal(anna.confirmations(), 1);
  server.logged = rotated;
  assert.equal(await anna.pins.trust("boris", rotated), rotated);
  assert.equal(anna.blocked.size, 0);
});

test("после восстановления журнала подмененный раньше ключ закрывает чат", async () => {
  const server = { cloud: emptyCloud(), generation: 1, logged: fake };
  const anna = device(server);
  await anna.pins.load(NOTHING);
  await anna.pins.trust("boris", fake);
  // Сервер объявил всем одно восстановление и вернул настоящий ключ
  Object.assign(server, { generation: 2, logged: real });
  anna.pins.recheck();
  await anna.settled();
  assert.ok(anna.blocked.has("boris"));
  await assert.rejects(anna.pins.settle("boris"), KeysChangedError);
  await assert.rejects(anna.pins.trust("boris", fake), KeysChangedError);
});

test("пока журнал не ответил после восстановления, отправка стоит", async () => {
  const server = { cloud: cloudWith({ fingerprint: real }), generation: 2, logged: real, isDown: true };
  const anna = device(server);
  await anna.pins.load(NOTHING);
  await assert.rejects(anna.settled(), ClientError);
  await assert.rejects(anna.pins.settle("boris"), ClientError);
  server.isDown = false;
  await anna.pins.settle("boris");
  assert.equal(anna.blocked.size, 0);
});

test("сервер не может скрыть или испортить запомненные ключи", async () => {
  const underOldKeys = cloudWith({ fingerprint: fake }, 7);
  for (const cloud of [NOTHING, new Uint8Array([1, 0xff, 0xff]), underOldKeys]) {
    const anna = device({ cloud, generation: 1, logged: fake });
    await assert.rejects(anna.pins.load(NOTHING));
  }
});

test("два устройства с разными ключами одной версии закрывают чат", async () => {
  const server = { cloud: cloudWith({ fingerprint: fake }), generation: 1, logged: real };
  const anna = device(server);
  await anna.pins.load(cloudWith({ fingerprint: real }).slice(1));
  await anna.settled();
  assert.ok(anna.blocked.has("boris"));
});

test("обычная смена ключей на другом устройстве чат не закрывает", async () => {
  const newer = { fingerprint: rotated.slice(1), version: 2 };
  const server = { cloud: cloudWith(newer), generation: 1, logged: rotated };
  const anna = device(server);
  await anna.pins.load(cloudWith({ fingerprint: real }).slice(1));
  await anna.settled();
  assert.equal(await anna.pins.trust("boris", rotated), rotated);
  assert.equal(anna.blocked.size, 0);
});

test("после сброса пароля испорченный вором список не закрывает чаты", async () => {
  const server = { cloud: cloudWith({ fingerprint: fake }, 7), generation: 1, logged: real };
  const account = { first_private_version: () => 1, seal_private_data: () => emptyCloud() };
  server.cloud = PeerPins.firstVersion(account);
  // Устройство, где сбросили пароль, и следующее, где с ним вошли
  const first = device(server);
  first.pins.startNew();
  const second = device(server);
  await second.pins.load(NOTHING);
  for (const anna of [first, second]) {
    await anna.pins.settle("boris");
    assert.equal(await anna.pins.trust("boris", real), real);
    assert.equal(anna.blocked.size, 0);
  }
});

/** Ждёт, пока отложенная запись дойдёт до сервера. */
const saved = (server, previous) =>
  vi.waitFor(() => assert.notEqual(server.cloud, previous), { timeout: 1_000 });

test("закреплённый чат сразу сохраняется и виден на другом устройстве", async () => {
  const server = { cloud: emptyCloud(), generation: 1, logged: real };
  const [phone, laptop] = [device(server), device(server)];
  await Promise.all([phone.pins.load(NOTHING), laptop.pins.load(NOTHING)]);
  const before = server.cloud;
  phone.pins.pinnedChats.toggle("boris");
  await saved(server, before);
  assert.deepEqual(laptop.pins.pinnedChats.list(), []);
  await laptop.pins.noteSaved(2);
  assert.deepEqual(laptop.pins.pinnedChats.list(), ["boris"]);
  assert.deepEqual(decodeMessage(PRIVATE_DATA_SCHEMA, server.local).pinned_chats, ["boris"]);
});

test("собственное изменение с сервера не загружается", async () => {
  const server = { cloud: emptyCloud(), generation: 1, logged: real };
  const anna = device(server);
  await anna.pins.load(NOTHING);
  const loads = server.loads;
  // О версии 2 сервер сообщает раньше, чем отвечает на запрос, который её создал
  server.onStore = () => anna.pins.noteSaved(2);
  const before = server.cloud;
  anna.pins.pinnedChats.toggle("boris");
  await saved(server, before);
  await vi.waitFor(() => assert.ok(server.isStored));
  await anna.pins.noteSaved(2);
  assert.equal(server.loads, loads);
  await anna.pins.noteSaved(3);
  assert.equal(server.loads, loads + 1);
});

test("запись о ключах переживает кодирование", () => {
  const pin = { username: "boris", fingerprint: real, version: 3, generation: 1_790_000_000_000, unverified: [fake] };
  const saved = decodeMessage(PRIVATE_DATA_SCHEMA, encodeMessage(PRIVATE_DATA_SCHEMA, { pins: [pin] }));
  assert.deepEqual({ ...saved.pins[0] }, pin);
});

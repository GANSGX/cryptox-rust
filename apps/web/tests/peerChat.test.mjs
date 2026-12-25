// Сервер подменил собеседника, а собственные ключи чата это выдают.
import assert from "node:assert/strict";
import { test } from "vitest";

const { PeerChat } = await import("../src/lib/e2ee/peerChat.ts");
const { ClientError, KeysChangedError, KeysOutdatedError } = await import("../src/lib/errors.ts");

const KEYS = new Uint8Array([1]);
/** Записи сервера: 1 годная, 2 испорченная, 3 выдана настоящему собеседнику, а не этому. */
const [GOOD, BROKEN, PROOF] = [1, 2, 3].map((kind) => new Uint8Array([kind]));

class SecureChat {
  peer_user_id = () => new Uint8Array(16);
  add_key(_account, record) {
    if (record[0] !== 1) throw new Error("не подошел");
  }
  disproves_peer = (_account, record) => record[0] === 3;
  key_age_ms = () => Number.POSITIVE_INFINITY;
  next_key = () => new Uint8Array(1);
  has_key = () => true;
  open() {
    throw new Error("не расшифровать");
  }
  free() {}
}

/** Первый байт конверта: ноль значит, что его не разобрать. */
function describe_envelope([kind]) {
  if (kind === 0) throw new Error("не конверт");
  const id = new Uint8Array(16);
  return { message_id: id, sender_user_id: id, key_epoch: 1, revision: 0, free() {} };
}

function chatWith(records, onCall = async () => {}) {
  const blocked = [];
  const sent = [];
  const owner = {
    username: "anna",
    crypto: { SecureChat, describe_envelope },
    account: {},
    pins: { trust: async (_peer, keys) => keys, settle: async () => {} },
    log: { block: (name) => blocked.push(name), settle: async () => {}, view: () => new Uint8Array(0), comparePeer() {} },
    call: async (req) => {
      sent.push(req);
      await onCall(req);
      return { public_keys: KEYS, chat_keys: records, has_more: false };
    },
  };
  return { chat: new PeerChat(owner, "boris", KEYS), blocked, sent };
}

test("ключ чата, выданный настоящему собеседнику, закрывает чат с подставным", async () => {
  const { chat, blocked, sent } = chatWith([GOOD, PROOF]);
  await assert.rejects(chat.loadKeys(), KeysChangedError);
  assert.deepEqual(blocked, ["boris"]);
  // До создания нового ключа для подставного собеседника дело не доходит
  await assert.rejects(chat.seal({ decrypted_text: "секрет" }), KeysChangedError);
  assert.ok(sent.every((req) => !req.chat_key));
});

test("просто испорченный ключ чат не закрывает", async () => {
  const { chat, blocked } = chatWith([GOOD, BROKEN]);
  await chat.loadKeys();
  assert.deepEqual(blocked, []);
});

test("собеседник сменил ключи: ключ чата создаётся заново, но один раз", async () => {
  for (const failures of [1, 2]) {
    let refusals = 0;
    const { chat } = chatWith([GOOD], async (req) => {
      if (!req.chat_key || refusals === failures) return;
      refusals += 1;
      throw new KeysOutdatedError("ключи устарели");
    });
    // Сервер так и не вернул годного ключа, поэтому отправить нечем
    await assert.rejects(chat.seal({ decrypted_text: "привет" }), ClientError);
    assert.equal(refusals, failures);
  }
});

test("испорченный конверт пропускается, а нерасшифрованный виден", async () => {
  const { chat } = chatWith([GOOD]);
  const [broken, foreign] = [new Uint8Array([0]), new Uint8Array([1])];
  const shown = await chat.open([{ envelope: broken }, { envelope: foreign }]);
  assert.equal(shown.length, 1);
  assert.equal(shown[0].is_undecryptable, true);
  assert.equal(shown[0].sender_username, "boris");
});

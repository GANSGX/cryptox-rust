// Сервер подменил собеседника, а собственные ключи чата это выдают.
import assert from "node:assert/strict";
import { after, test } from "node:test";
import { loadModules } from "./modules.mjs";

const { load, close } = await loadModules();
after(close);
const { PeerChat } = await load("lib/e2ee/peerChat.ts");
const { KeysChangedError } = await load("lib/errors.ts");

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
  free() {}
}

function chatWith(records) {
  const blocked = [];
  const sent = [];
  const owner = {
    username: "anna",
    crypto: { SecureChat },
    account: {},
    pins: { trust: async (_peer, keys) => keys, settle: async () => {} },
    log: { block: (name) => blocked.push(name), settle: async () => {}, view: () => new Uint8Array(0) },
    call: async (req) => {
      sent.push(req);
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

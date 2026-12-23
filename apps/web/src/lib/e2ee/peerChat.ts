import { sameBytes, toHex } from "../bytes";
import { ClientError, KeysChangedError } from "../errors";
import {
  ClientWireOp,
  type ClientDecryptedMessageItem,
  type ClientWireRequest,
  type ClientWireResponse,
  type StoredMessage,
} from "../protoWire";
import { nextMessageTime, serverNow } from "../serverClock";
import type { Account, Crypto, SecureChat } from "./crypto";
import { decodePayload, encodePayload, mediaIdsOf, type MessageContent } from "./messagePayload";
import type { PeerPins } from "./peerPins";

/** Новый ключ раз в неделю: утечка одного ключа открывает только часть переписки. */
const KEY_LIFETIME_MS = 7 * 24 * 60 * 60 * 1000;
const MAX_REMEMBERED_MESSAGES = 20_000;
const UNDECRYPTABLE_TEXT = "Не удалось расшифровать сообщение";

export interface ChatOwner {
  readonly username: string;
  readonly crypto: Crypto;
  readonly account: Account;
  readonly pins: PeerPins;
  call(req: ClientWireRequest): Promise<ClientWireResponse>;
}

/** Время создания записано в первых 48 битах номера сообщения. */
function timestampOf(messageId: string): number {
  return Number.parseInt(messageId.slice(0, 12), 16);
}

/** Личный чат: его ключи и уже расшифрованные сообщения. */
export class PeerChat {
  private readonly secure: SecureChat;
  private readonly peerUserId: string;
  private readonly opened = new Map<string, ClientDecryptedMessageItem>();
  /** Ключи с номерами до этого загружены все подряд. */
  private loadedThrough = 0;
  private loadingKeys: Promise<void> | undefined;
  private preparingKey: Promise<void> | undefined;

  constructor(
    private readonly owner: ChatOwner,
    readonly peer: string,
    private readonly publicKeys: Uint8Array,
  ) {
    this.secure = new owner.crypto.SecureChat(publicKeys);
    if (this.secure.peer_username() !== peer) {
      this.close();
      throw new KeysChangedError(peer);
    }
    try {
      owner.pins.check(peer, this.secure.peer_fingerprint());
    } catch (err) {
      this.close();
      throw err;
    }
    this.peerUserId = toHex(this.secure.peer_user_id());
  }

  close(): void {
    this.secure.free();
  }

  safetyCode(): string {
    return this.secure.safety_code(this.owner.account);
  }

  addKey(record: Uint8Array): void {
    try {
      this.secure.add_key(this.owner.account, record);
    } catch {
      // Сообщения с этим ключом будут показаны как нерасшифрованные
      console.warn("Ключ чата не прошел проверку");
    }
  }

  loadKeys(): Promise<void> {
    this.loadingKeys ??= this.fetchKeys().finally(() => {
      this.loadingKeys = undefined;
    });
    return this.loadingKeys;
  }

  acceptKeys(resp: ClientWireResponse): void {
    if (!sameBytes(resp.public_keys, this.publicKeys)) throw new KeysChangedError(this.peer);
    resp.chat_keys.forEach((record) => this.addKey(record));
  }

  private async fetchKeys(): Promise<void> {
    for (;;) {
      const resp = await this.owner.call({
        op: ClientWireOp.FetchChatKeys,
        peer_username: this.peer,
        after_epoch: this.loadedThrough,
      });
      this.acceptKeys(resp);
      this.loadedThrough += resp.chat_keys.length;
      if (!resp.has_more || resp.chat_keys.length === 0) return;
    }
  }

  /** Расшифровывает сообщения сервера. Поврежденное остается в ленте с пояснением. */
  async open(stored: StoredMessage[]): Promise<ClientDecryptedMessageItem[]> {
    if (stored.some((message) => this.needsKeys(message.envelope))) await this.loadKeys();
    if (this.opened.size > MAX_REMEMBERED_MESSAGES) this.opened.clear();
    return stored.map((message) => this.openOne(message)).filter((item) => item !== null);
  }

  private needsKeys(envelope: Uint8Array): boolean {
    const epoch = this.describe(envelope)?.epoch ?? 0;
    return epoch > this.loadedThrough && !this.secure.has_key(epoch);
  }

  private describe(envelope: Uint8Array) {
    try {
      const info = this.owner.crypto.describe_envelope(envelope);
      const result = {
        id: toHex(info.message_id),
        sender: toHex(info.sender_user_id),
        epoch: info.key_epoch,
        revision: info.revision,
      };
      info.free();
      return result;
    } catch {
      return null;
    }
  }

  private openOne(stored: StoredMessage): ClientDecryptedMessageItem | null {
    const info = this.describe(stored.envelope);
    if (!info) return null;
    const known = this.opened.get(info.id);
    if (known && sameBytes(known.envelope, stored.envelope)) {
      return known.is_read_by_peer === stored.is_read_by_peer
        ? known
        : { ...known, is_read_by_peer: stored.is_read_by_peer };
    }
    const base: ClientDecryptedMessageItem = {
      sender_username: info.sender === this.peerUserId ? this.peer : this.owner.username,
      message_id: info.id,
      timestamp_ms: timestampOf(info.id),
      is_read_by_peer: stored.is_read_by_peer,
      decrypted_text: UNDECRYPTABLE_TEXT,
      reply_to_message_id: "",
      reply_to_sender: "",
      reply_to_text: "",
      is_edited: info.revision > 0,
      envelope: stored.envelope,
    };
    try {
      const payload = this.secure.open(this.owner.account, stored.envelope);
      const item = { ...base, ...decodePayload(payload) };
      this.opened.set(info.id, item);
      return item;
    } catch {
      return { ...base, is_undecryptable: true };
    }
  }

  /** Шифрует сообщение. `replaces`: прежний конверт, если это правка. */
  async seal(content: MessageContent, replaces?: Uint8Array): Promise<Uint8Array> {
    const payload = encodePayload(content);
    await this.prepareKey();
    return this.secure.seal(
      this.owner.account,
      payload,
      mediaIdsOf(content),
      replaces,
      nextMessageTime(),
    );
  }

  /** Гарантирует действующий ключ. Одновременные отправки ждут один и тот же ключ. */
  private prepareKey(): Promise<void> {
    if (this.secure.key_age_ms(serverNow()) < KEY_LIFETIME_MS) return Promise.resolve();
    this.preparingKey ??= this.rotateKey().finally(() => {
      this.preparingKey = undefined;
    });
    return this.preparingKey;
  }

  private async rotateKey(): Promise<void> {
    await this.loadKeys();
    if (this.secure.key_age_ms(serverNow()) < KEY_LIFETIME_MS) return;
    try {
      const resp = await this.owner.call({
        op: ClientWireOp.PublishChatKey,
        peer_username: this.peer,
        chat_key: this.secure.next_key(this.owner.account, serverNow()),
      });
      // Собеседник мог успеть раньше: действует тот ключ, который вернул сервер
      this.acceptKeys(resp);
    } catch (err) {
      const hasUsableKey = Number.isFinite(this.secure.key_age_ms(serverNow()));
      if (err instanceof KeysChangedError || !hasUsableKey) throw err;
    }
    if (!Number.isFinite(this.secure.key_age_ms(serverNow()))) {
      throw new ClientError("Не удалось создать ключ чата. Повторите отправку");
    }
  }
}

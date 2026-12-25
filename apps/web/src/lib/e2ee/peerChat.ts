import { sameBytes, toHex } from "../bytes";
import { ClientError, KeysChangedError, KeysOutdatedError } from "../errors";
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
import type { KeyLogGuard } from "./keyLog";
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
  readonly log: KeyLogGuard;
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
  /** Журнал ключей, каким его видел собеседник в последнем открытом сообщении. */
  private latestLogView = new Uint8Array(0);
  private loadingKeys: Promise<void> | undefined;
  private preparingKey: Promise<void> | undefined;

  constructor(
    private readonly owner: ChatOwner,
    readonly peer: string,
    /** Ключи собеседника, уже проверенные `PeerPins`. */
    private publicKeys: Uint8Array,
  ) {
    this.secure = new owner.crypto.SecureChat(publicKeys);
    this.peerUserId = toHex(this.secure.peer_user_id());
  }

  close(): void {
    this.secure.free();
  }

  /** Возвращает `false`, если этот ключ чата доказывает, что собеседник подменен. */
  addKey(record: Uint8Array): boolean {
    try {
      this.secure.add_key(this.owner.account, record);
      return true;
    } catch {
      // Сообщения с этим ключом будут показаны как нерасшифрованные
      console.warn("Ключ чата не прошел проверку");
      return !this.secure.disproves_peer(this.owner.account, record);
    }
  }

  loadKeys(): Promise<void> {
    this.loadingKeys ??= this.fetchKeys().finally(() => {
      this.loadingKeys = undefined;
    });
    return this.loadingKeys;
  }

  private async acceptKeys(resp: ClientWireResponse): Promise<void> {
    if (!sameBytes(resp.public_keys, this.publicKeys)) {
      const keys = await this.owner.pins.trust(this.peer, resp.public_keys);
      this.secure.update_peer(keys);
      this.publicKeys = keys;
    }
    for (const record of resp.chat_keys) {
      if (this.addKey(record)) continue;
      this.owner.log.block(this.peer);
      throw new KeysChangedError(this.peer);
    }
  }

  private async fetchKeys(): Promise<void> {
    for (;;) {
      const resp = await this.owner.call({
        op: ClientWireOp.FetchChatKeys,
        peer_username: this.peer,
        after_epoch: this.loadedThrough,
      });
      await this.acceptKeys(resp);
      this.loadedThrough += resp.chat_keys.length;
      if (!resp.has_more || resp.chat_keys.length === 0) return;
    }
  }

  /** Расшифровывает сообщения сервера. Поврежденное остается в ленте с пояснением. */
  async open(stored: StoredMessage[]): Promise<ClientDecryptedMessageItem[]> {
    if (stored.some((message) => this.needsKeys(message.envelope))) await this.loadKeys();
    if (this.opened.size > MAX_REMEMBERED_MESSAGES) this.opened.clear();
    const items = stored.map((message) => this.openOne(message)).filter((item) => item !== null);
    this.owner.log.comparePeer(this.peer, this.latestLogView);
    return items;
  }

  /** Номер сообщения внутри конверта. */
  idOf(envelope: Uint8Array): string {
    return this.describe(envelope)?.id ?? "";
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
      const { content, logView } = decodePayload(this.secure.open(stored.envelope));
      if (info.sender === this.peerUserId) this.latestLogView = logView;
      // Автора цитаты вписал отправитель, а в чате писали только двое
      const quoted = content.reply_to_sender ?? "";
      const isAuthorKnown = quoted === this.peer || quoted === this.owner.username;
      const item = {
        ...base,
        ...content,
        reply_to_sender: isAuthorKnown ? quoted : "",
      };
      this.opened.set(info.id, item);
      return item;
    } catch {
      return { ...base, is_undecryptable: true };
    }
  }

  /** Шифрует сообщение. `replaces`: прежний конверт, если это правка. */
  async seal(content: MessageContent, replaces?: Uint8Array): Promise<Uint8Array> {
    await this.owner.log.settle(this.peer);
    await this.owner.pins.settle(this.peer);
    const payload = encodePayload(content, this.owner.log.view());
    await this.prepareKey();
    return this.secure.seal(
      this.owner.account,
      payload,
      mediaIdsOf(content),
      replaces,
      nextMessageTime(),
    );
  }

  private keyAge(): number {
    return this.secure.key_age_ms(this.owner.account, serverNow());
  }

  /** Гарантирует действующий ключ. Одновременные отправки ждут один и тот же ключ. */
  private prepareKey(): Promise<void> {
    if (this.keyAge() < KEY_LIFETIME_MS) return Promise.resolve();
    this.preparingKey ??= this.rotateKey().finally(() => {
      this.preparingKey = undefined;
    });
    return this.preparingKey;
  }

  private async rotateKey(): Promise<void> {
    await this.loadKeys();
    if (this.keyAge() < KEY_LIFETIME_MS) return;
    try {
      await this.publishKey();
    } catch (err) {
      if (err instanceof KeysChangedError || !Number.isFinite(this.keyAge())) throw err;
    }
    if (!Number.isFinite(this.keyAge())) {
      throw new ClientError("Не удалось создать ключ чата. Повторите отправку");
    }
  }

  private async publishKey(isRetry = false): Promise<void> {
    try {
      const resp = await this.owner.call({
        op: ClientWireOp.PublishChatKey,
        peer_username: this.peer,
        chat_key: this.secure.next_key(this.owner.account, serverNow()),
      });
      // Собеседник мог успеть раньше: действует тот ключ, который вернул сервер
      await this.acceptKeys(resp);
    } catch (err) {
      if (isRetry || !(err instanceof KeysOutdatedError)) throw err;
      await this.loadKeys();
      await this.publishKey(true);
    }
  }
}

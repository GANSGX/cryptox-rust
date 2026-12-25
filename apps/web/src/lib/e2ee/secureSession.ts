import { ClientError } from "../errors";
import {
  callServer,
  callServerReliably,
  ClientWireOp,
  type ClientWireRequest,
  type ClientWireResponse,
  type WireDirectoryPeer,
} from "../protoWire";
import { loadCrypto, type Account, type Crypto } from "./crypto";
import { KeyLogGuard } from "./keyLog";
import { saveDeviceState, wipeDeviceState } from "./keyStore";
import { PeerChat } from "./peerChat";
import { PeerPins } from "./peerPins";

/** Открытый аккаунт: ключи в памяти, чаты и запросы к серверу от его имени. */
export class SecureSession {
  readonly pins: PeerPins;
  readonly log: KeyLogGuard;
  private readonly chats = new Map<string, Promise<PeerChat>>();
  private isClosed = false;

  private constructor(
    readonly username: string,
    readonly crypto: Crypto,
    readonly account: Account,
  ) {
    this.pins = new PeerPins(this);
    this.log = new KeyLogGuard(this, () => {
      this.pins.scheduleSave();
      this.pins.recheck();
    });
  }

  /** `localData`: копия личных данных с этого устройства. */
  static async start(
    username: string,
    account: Account,
    localData: Uint8Array,
  ): Promise<SecureSession> {
    const session = new SecureSession(username, await loadCrypto(), account);
    await session.pins.load(localData);
    session.log.watch();
    return session;
  }

  /** Аккаунт или его ключи только что созданы, загружать нечего. */
  static async startNew(username: string, account: Account): Promise<SecureSession> {
    const session = new SecureSession(username, await loadCrypto(), account);
    session.pins.startNew();
    session.log.watch();
    return session;
  }

  /** Имя отправителя сверяет сервер: вкладка другого аккаунта не сможет писать от его лица. */
  call(req: ClientWireRequest): Promise<ClientWireResponse> {
    return callServer({ caller_username: this.username, ...req });
  }

  callReliably(req: ClientWireRequest): Promise<ClientWireResponse> {
    return callServerReliably({ caller_username: this.username, ...req });
  }

  async keepLocally(privateData: Uint8Array): Promise<void> {
    if (this.isClosed) return;
    await saveDeviceState(this.username, {
      master_secret: this.account.master_secret(),
      public_keys: this.account.key_chain(),
      previous_masters: this.account.previous_masters(),
      private_data: privateData,
    });
    // Выход мог случиться, пока ключи записывались
    if (this.isClosed) await wipeDeviceState(this.username);
  }

  chat(peer: string): Promise<PeerChat> {
    return this.remember(peer, async () => {
      const resp = await this.call({ op: ClientWireOp.FetchChatKeys, peer_username: peer });
      const chat = new PeerChat(this, peer, await this.pins.trust(peer, resp.public_keys));
      if (resp.chat_keys.length > 0) await chat.loadKeys();
      return chat;
    });
  }

  /** Чат из карточки списка: ее ключей хватает, чтобы показать последнее сообщение. */
  chatFromCard(card: WireDirectoryPeer): Promise<PeerChat> {
    if (card.public_keys.length === 0) return this.chat(card.username);
    return this.remember(card.username, async () => {
      const keys = await this.pins.trust(card.username, card.public_keys);
      const chat = new PeerChat(this, card.username, keys);
      const isTrusted = card.last_message_key.length === 0 || chat.addKey(card.last_message_key);
      // Карточка могла устареть. Окончательно решат все ключи чата
      if (!isTrusted) await chat.loadKeys();
      return chat;
    });
  }

  private async remember(peer: string, open: () => Promise<PeerChat>): Promise<PeerChat> {
    this.log.assertUsable(peer);
    const known = this.chats.get(peer);
    if (known) return known;
    const opening = open();
    this.chats.set(peer, opening);
    opening.catch(() => this.chats.delete(peer));
    return opening;
  }

  close(): void {
    this.isClosed = true;
    this.pins.close();
    this.log.close();
    for (const chat of this.chats.values()) {
      chat.then((opened) => opened.close()).catch(() => undefined);
    }
    this.chats.clear();
    this.account.free();
  }
}

let current: SecureSession | null = null;

export function setCurrentSession(session: SecureSession | null): void {
  current?.close();
  current = session;
}

export function currentSession(): SecureSession {
  if (!current) throw new ClientError("Войдите в аккаунт");
  return current;
}

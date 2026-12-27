import { sameBytes, toHex } from "../bytes";
import { ClientError, KeysChangedError } from "../errors";
import { PRIVATE_DATA_SCHEMA, type KeyPin, type PrivateData } from "../proto/payloadSchema";
import { decodeMessage, encodeMessage } from "../proto/protoTable";
import { ClientWireOp, type ClientWireRequest, type ClientWireResponse } from "../protoWire";
import type { Account, Crypto } from "./crypto";
import type { KeyLogGuard } from "./keyLog";
import { PinnedChats } from "./pinnedChats";

const SAVE_DELAY_MS = 1_500;
const MAX_SAVE_ATTEMPTS = 4;
const NO_DATA = new Uint8Array(0);

type Identity = Pick<KeyPin, "username" | "fingerprint" | "version">;

export interface PinsOwner {
  readonly account: Account;
  readonly crypto: Crypto;
  readonly log: KeyLogGuard;
  call(req: ClientWireRequest): Promise<ClientWireResponse>;
  callReliably(req: ClientWireRequest): Promise<ClientWireResponse>;
  /** Сохраняет копию на устройстве. */
  keepLocally(data: Uint8Array): Promise<void>;
}

/** Объединяет записи двух устройств. Если ключи разные, журнал должен подтвердить и те и другие. */
function combine(known: KeyPin, other: KeyPin): KeyPin {
  const isSame = sameBytes(known.fingerprint, other.fingerprint);
  const newer = known.version >= other.version ? known : other;
  const unverified: Uint8Array[] = [];
  for (const print of [
    known.fingerprint,
    other.fingerprint,
    ...known.unverified,
    ...other.unverified,
  ]) {
    const isListed = [newer.fingerprint, ...unverified].some((seen) => sameBytes(seen, print));
    if (!isListed) unverified.push(print);
  }
  const generation = isSame ? Math.max(known.generation, other.generation) : 0;
  return { ...newer, generation, unverified };
}

/**
 * Запомненные ключи собеседников. Новые ключи принимаются, только если их подтвердил открытый
 * журнал, а замену подписали прежние. После восстановления журнала из копии все ключи
 * подтверждаются заново: подмена могла быть в той его части, которая «пропала». Список лежит
 * на сервере зашифрованным, поэтому известен на всех устройствах.
 */
export class PeerPins {
  private readonly pins = new Map<string, KeyPin>();
  readonly pinnedChats = new PinnedChats(() => this.scheduleSave(0));
  private cloudVersion = 0;
  /** Версия, которую это устройство сохраняет прямо сейчас. */
  private sentVersion = 0;
  private timer: number | undefined;

  constructor(private readonly owner: PinsOwner) {}

  /**
   * Личные данные новых ключей аккаунта: сервер получает их вместе с самими ключами. После
   * сброса пароля список пуст: прежний мог испортить вор и навсегда закрыть хозяину чаты.
   */
  static firstVersion(account: Account): Uint8Array {
    return account.seal_private_data(account.first_private_version(), NO_DATA);
  }

  /** Ключи только что созданы: на сервере лежит `firstVersion`. */
  startNew(): void {
    this.cloudVersion = this.owner.account.first_private_version();
  }

  async load(localData: Uint8Array): Promise<void> {
    await this.merge(localData);
    await this.reload();
  }

  /** Забирает то, что сохранили другие устройства. */
  async reload(): Promise<void> {
    const resp = await this.owner.callReliably({ op: ClientWireOp.FetchPrivateData });
    await this.mergeCloud(resp.private_data);
    this.recheck();
  }

  /** На сервере появилась версия `version`. Свою собственную загружать незачем. */
  async noteSaved(version: number): Promise<void> {
    if (version > Math.max(this.cloudVersion, this.sentVersion)) await this.reload();
  }

  /**
   * Возвращает ключи человека, которым можно верить. Они могут быть новее предложенных.
   * Бросает `KeysChangedError`, если сервер выдал чужие ключи.
   */
  async trust(username: string, offered: Uint8Array): Promise<Uint8Array> {
    const pin = this.pins.get(username);
    const isKnown =
      pin && this.isFresh(pin) && sameBytes(pin.fingerprint, this.identify(username, offered).fingerprint);
    return isKnown ? offered : this.confirm(username);
  }

  /** Перед отправкой: ключи подтверждены журналом в том виде, какой он сейчас. */
  async settle(username: string): Promise<void> {
    const pin = this.pins.get(username);
    if (!pin || !this.isFresh(pin)) await this.confirm(username);
  }

  /** Подтверждает в фоне все ключи, которые проверены по прежнему поколению журнала. */
  recheck(): void {
    if (this.stale().length > 0) this.owner.log.pursueKeys(() => this.confirmStale());
  }

  private isFresh(pin: KeyPin): boolean {
    const generation = this.owner.log.generation();
    return generation > 0 && pin.generation === generation && pin.unverified.length === 0;
  }

  private stale(): string[] {
    return [...this.pins.values()].filter((pin) => !this.isFresh(pin)).map((pin) => pin.username);
  }

  private async confirmStale(): Promise<void> {
    let failure: unknown;
    let generation: number;
    do {
      generation = this.owner.log.generation();
      failure = undefined;
      for (const username of this.stale()) {
        try {
          await this.confirm(username);
        } catch (err) {
          // Подмена закрыла чат с этим человеком, остальных проверяем дальше
          if (err instanceof KeysChangedError) continue;
          if (!(err instanceof ClientError) || err.isOffline) throw err;
          failure = err;
        }
      }
      // Пока шла проверка, сервер мог восстановиться из копии еще раз
    } while (generation !== this.owner.log.generation());
    if (failure) throw failure;
  }

  /** Берет ключи из журнала. Все, что устройства помнили раньше, обязано быть в их цепочке. */
  private async confirm(username: string): Promise<Uint8Array> {
    const { keys, generation } = await this.owner.log.confirm(username);
    const pin = this.pins.get(username);
    const remembered = pin ? [pin.fingerprint, ...pin.unverified] : [];
    let identity: Identity;
    try {
      identity = this.identify(username, keys, remembered);
    } catch (err) {
      this.owner.log.block(username);
      throw err;
    }
    this.pins.set(username, { ...identity, generation, unverified: [] });
    this.scheduleSave();
    return keys;
  }

  /** `remembered`: ключи, которые обязаны быть в цепочке. */
  private identify(
    username: string,
    keys: Uint8Array,
    remembered: readonly Uint8Array[] = [],
  ): Identity {
    try {
      const identity = new this.owner.crypto.PeerIdentity(keys);
      const isExpected =
        identity.username() === username && remembered.every((print) => identity.knows(print));
      const found = { username, fingerprint: identity.fingerprint(), version: identity.version() };
      identity.free();
      if (isExpected) return found;
    } catch {
      // Ниже: ключи без верных подписей ничем не лучше чужих
    }
    throw new KeysChangedError(username);
  }

  close(): void {
    window.clearTimeout(this.timer);
  }

  scheduleSave(delayMs = SAVE_DELAY_MS): void {
    window.clearTimeout(this.timer);
    this.timer = window.setTimeout(() => {
      // Не сохранилось сейчас: список останется в памяти и уйдет со следующим изменением
      this.save().catch(() => undefined);
    }, delayMs);
  }

  private encode(): Uint8Array {
    return encodeMessage(PRIVATE_DATA_SCHEMA, {
      pins: [...this.pins.values()],
      key_log: this.owner.log.memory(),
      ...this.pinnedChats.data(),
    });
  }

  private async save(): Promise<void> {
    await this.owner.keepLocally(this.encode());
    for (let attempt = 0; attempt < MAX_SAVE_ATTEMPTS; attempt += 1) {
      const data = this.encode();
      const version = this.cloudVersion + 1;
      this.sentVersion = version;
      const blob = this.owner.account.seal_private_data(version, data);
      const resp = await this.owner
        .call({ op: ClientWireOp.StorePrivateData, private_data: blob })
        .finally(() => {
          this.sentVersion = 0;
        });
      if (toHex(resp.private_data) === toHex(blob)) {
        this.cloudVersion = Math.max(this.cloudVersion, version);
        return;
      }
      // Другое устройство успело раньше: объединяем и сохраняем следующую версию
      await this.mergeCloud(resp.private_data);
      this.recheck();
    }
  }

  /**
   * Личные данные есть у каждого аккаунта и заперты действующими ключами. Если сервер их не
   * отдал, испортил или прислал прежние, он прячет запомненные ключи: начинать с чистого листа
   * нельзя.
   */
  private async mergeCloud(blob: Uint8Array): Promise<void> {
    let opened: { version: number; data: Uint8Array };
    try {
      const data = this.owner.account.open_private_data(blob);
      opened = { version: data.version, data: data.data };
      data.free();
    } catch {
      throw new ClientError("Сервер не отдал сохраненные данные аккаунта. Попробуйте позже");
    }
    this.cloudVersion = opened.version;
    await this.merge(opened.data);
  }

  private async merge(data: Uint8Array): Promise<void> {
    const saved = decodeMessage<PrivateData>(PRIVATE_DATA_SCHEMA, data);
    for (const pin of saved.pins) {
      const known = this.pins.get(pin.username);
      this.pins.set(pin.username, known ? combine(known, pin) : pin);
    }
    this.pinnedChats.merge(saved);
    await this.owner.log.absorb(saved.key_log);
  }
}

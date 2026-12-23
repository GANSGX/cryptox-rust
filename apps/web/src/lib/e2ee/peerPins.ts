import { sameBytes, toHex } from "../bytes";
import { KeysChangedError } from "../errors";
import { PRIVATE_DATA_SCHEMA, type KeyPin, type PrivateData } from "../proto/payloadSchema";
import { decodeMessage, encodeMessage } from "../proto/protoTable";
import { ClientWireOp, type ClientWireRequest, type ClientWireResponse } from "../protoWire";
import type { Account, Crypto } from "./crypto";
import type { KeyLogGuard } from "./keyLog";

const SAVE_DELAY_MS = 1_500;
const MAX_SAVE_ATTEMPTS = 4;

export interface PinsOwner {
  readonly account: Account;
  readonly crypto: Crypto;
  readonly log: KeyLogGuard;
  call(req: ClientWireRequest): Promise<ClientWireResponse>;
  callReliably(req: ClientWireRequest): Promise<ClientWireResponse>;
  /** Сохраняет копию на устройстве. */
  keepLocally(data: Uint8Array): Promise<void>;
}

/**
 * Запомненные ключи собеседников. Новые ключи принимаются, только если их подтвердил открытый
 * журнал, а замену подписали прежние. Список лежит на сервере зашифрованным, поэтому известен
 * на всех устройствах.
 */
export class PeerPins {
  private readonly pins = new Map<string, KeyPin>();
  private cloudVersion = 0;
  private timer: number | undefined;

  constructor(private readonly owner: PinsOwner) {}

  /** `trustsOldKeys`: ключи аккаунта сменились только что, данные еще заперты прежними. */
  async load(localData: Uint8Array, trustsOldKeys: boolean): Promise<void> {
    await this.merge(localData);
    const resp = await this.owner.callReliably({ op: ClientWireOp.FetchPrivateData });
    await this.mergeCloud(resp.private_data, trustsOldKeys);
    if (trustsOldKeys) this.scheduleSave();
  }

  /**
   * Возвращает ключи человека, которым можно верить. Они могут быть новее предложенных.
   * Бросает `KeysChangedError`, если сервер выдал чужие ключи.
   */
  async trust(username: string, offered: Uint8Array): Promise<Uint8Array> {
    const known = this.pins.get(username)?.fingerprint;
    if (known && sameBytes(known, this.identify(username, offered).fingerprint)) return offered;
    const confirmed = await this.owner.log.confirm(username);
    this.pins.set(username, this.identify(username, confirmed, known));
    this.scheduleSave();
    return confirmed;
  }

  /** `previous`: ключи, которые обязаны быть в цепочке. */
  private identify(username: string, keys: Uint8Array, previous?: Uint8Array): KeyPin {
    try {
      const identity = new this.owner.crypto.PeerIdentity(keys);
      const isExpected =
        identity.username() === username && (!previous || identity.knows(previous));
      const pin = { username, fingerprint: identity.fingerprint(), version: identity.version() };
      identity.free();
      if (isExpected) return pin;
    } catch {
      // Ниже: ключи без верных подписей ничем не лучше чужих
    }
    throw new KeysChangedError(username);
  }

  close(): void {
    window.clearTimeout(this.timer);
  }

  scheduleSave(): void {
    window.clearTimeout(this.timer);
    this.timer = window.setTimeout(() => {
      // Не сохранилось сейчас: список останется в памяти и уйдет со следующим изменением
      this.save().catch(() => undefined);
    }, SAVE_DELAY_MS);
  }

  private encode(): Uint8Array {
    return encodeMessage(PRIVATE_DATA_SCHEMA, {
      pins: [...this.pins.values()],
      key_log: this.owner.log.memory(),
    });
  }

  private async save(): Promise<void> {
    await this.owner.keepLocally(this.encode());
    for (let attempt = 0; attempt < MAX_SAVE_ATTEMPTS; attempt += 1) {
      const data = this.encode();
      const blob = this.owner.account.seal_private_data(this.cloudVersion + 1, data);
      const resp = await this.owner.call({
        op: ClientWireOp.StorePrivateData,
        private_data: blob,
      });
      if (toHex(resp.private_data) === toHex(blob)) {
        this.cloudVersion += 1;
        return;
      }
      // Другое устройство успело раньше: объединяем и сохраняем следующую версию
      await this.mergeCloud(resp.private_data, false);
    }
  }

  private async mergeCloud(blob: Uint8Array, trustsOldKeys: boolean): Promise<void> {
    if (blob.length === 0) return;
    try {
      const opened = this.owner.account.open_private_data(blob);
      const { version, is_current: isCurrent, data } = opened;
      opened.free();
      this.cloudVersion = version;
      // Прежние ключи мог украсть тот, кто подменил и данные: тогда все проверит журнал
      if (isCurrent || trustsOldKeys) await this.merge(data);
    } catch {
      console.warn("Личные данные с сервера не прошли проверку и пропущены");
    }
  }

  private async merge(data: Uint8Array): Promise<void> {
    const saved = decodeMessage<PrivateData>(PRIVATE_DATA_SCHEMA, data);
    for (const pin of saved.pins) {
      const known = this.pins.get(pin.username);
      if (!known || known.version < pin.version) this.pins.set(pin.username, pin);
    }
    await this.owner.log.absorb(saved.key_log);
  }
}

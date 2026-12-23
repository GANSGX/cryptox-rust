import { sameBytes, toHex } from "../bytes";
import { KeysChangedError } from "../errors";
import { PRIVATE_DATA_SCHEMA, type KeyPin } from "../proto/payloadSchema";
import { decodeMessage, encodeMessage } from "../proto/protoTable";
import { ClientWireOp, type ClientWireRequest, type ClientWireResponse } from "../protoWire";
import type { Account } from "./crypto";

const SAVE_DELAY_MS = 1_500;
const MAX_SAVE_ATTEMPTS = 4;

export interface PinsOwner {
  readonly account: Account;
  call(req: ClientWireRequest): Promise<ClientWireResponse>;
  callReliably(req: ClientWireRequest): Promise<ClientWireResponse>;
  /** Сохраняет копию на устройстве. */
  keepLocally(data: Uint8Array): Promise<void>;
}

/**
 * Запомненные ключи собеседников. При первом знакомстве ключ принимается, дальше он обязан
 * совпадать. Список лежит на сервере зашифрованным, поэтому известен на всех устройствах.
 */
export class PeerPins {
  private readonly pins = new Map<string, KeyPin>();
  private cloudVersion = 0;
  private timer: number | undefined;

  constructor(private readonly owner: PinsOwner) {}

  async load(localData: Uint8Array): Promise<void> {
    this.merge(localData);
    const resp = await this.owner.callReliably({ op: ClientWireOp.FetchPrivateData });
    this.mergeCloud(resp.private_data);
  }

  /** Бросает `KeysChangedError`, если сервер выдал не те ключи, что раньше. */
  check(username: string, fingerprint: Uint8Array): void {
    const known = this.pins.get(username);
    if (!known) {
      this.pins.set(username, { username, fingerprint, is_verified: false });
      this.scheduleSave();
    } else if (!sameBytes(known.fingerprint, fingerprint)) {
      throw new KeysChangedError(username);
    }
  }

  isVerified(username: string): boolean {
    return this.pins.get(username)?.is_verified ?? false;
  }

  /** Человек сверил код безопасности лично. */
  setVerified(username: string, isVerified: boolean): void {
    const known = this.pins.get(username);
    if (!known) return;
    this.pins.set(username, { ...known, is_verified: isVerified });
    this.scheduleSave();
  }

  close(): void {
    window.clearTimeout(this.timer);
  }

  private scheduleSave(): void {
    window.clearTimeout(this.timer);
    this.timer = window.setTimeout(() => {
      // Не сохранилось сейчас: список останется в памяти и уйдет со следующим изменением
      this.save().catch(() => undefined);
    }, SAVE_DELAY_MS);
  }

  private encode(): Uint8Array {
    return encodeMessage(PRIVATE_DATA_SCHEMA, { pins: [...this.pins.values()] });
  }

  private async save(): Promise<void> {
    await this.owner.keepLocally(this.encode());
    for (let attempt = 0; attempt < MAX_SAVE_ATTEMPTS; attempt += 1) {
      const blob = this.owner.account.seal_private_data(this.cloudVersion + 1, this.encode());
      const resp = await this.owner.call({
        op: ClientWireOp.StorePrivateData,
        private_data: blob,
      });
      if (toHex(resp.private_data) === toHex(blob)) {
        this.cloudVersion += 1;
        return;
      }
      // Другое устройство успело раньше: объединяем и сохраняем следующую версию
      this.mergeCloud(resp.private_data);
    }
  }

  private mergeCloud(blob: Uint8Array): void {
    if (blob.length === 0) return;
    try {
      const opened = this.owner.account.open_private_data(blob);
      this.cloudVersion = opened.version;
      this.merge(opened.data);
      opened.free();
    } catch {
      console.warn("Личные данные с сервера не прошли проверку и пропущены");
    }
  }

  private merge(data: Uint8Array): void {
    const { pins } = decodeMessage<{ pins: KeyPin[] }>(PRIVATE_DATA_SCHEMA, data);
    for (const pin of pins) {
      const known = this.pins.get(pin.username);
      if (!known) this.pins.set(pin.username, pin);
      else if (sameBytes(known.fingerprint, pin.fingerprint) && pin.is_verified) {
        this.pins.set(pin.username, pin);
      }
    }
  }
}

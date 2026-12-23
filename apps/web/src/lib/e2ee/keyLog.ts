import { KeysChangedError } from "../errors";
import { ClientWireOp, type ClientWireRequest, type ClientWireResponse } from "../protoWire";
import type { Account, Crypto, KeyLog, LogVerdict } from "./crypto";

/** Событие `window`: проверка ключей закрыла один или все чаты. */
export const KEYS_CHANGED_EVENT = "cryptox:keys-changed";

/** Записи о самом себе проверяются при входе и дальше с этим шагом. */
const OWN_CHECK_INTERVAL_MS = 6 * 60 * 60 * 1000;
const COMPARE_INTERVAL_MS = 10 * 60 * 1000;

export interface LogOwner {
  readonly username: string;
  readonly crypto: Crypto;
  readonly account: Account;
  call(req: ClientWireRequest): Promise<ClientWireResponse>;
}

function randomBelow(limit: number): number {
  const [value] = crypto.getRandomValues(new Uint32Array(1));
  return value % limit;
}

/**
 * Проверяет сервер по открытому журналу ключей. Подмена ключей закрывает чат, а обрыв связи
 * или сбой сервера остаются обычными ошибками.
 */
export class KeyLogGuard {
  private readonly log: KeyLog;
  /** Запросы идут по одному: каждый ответ продолжает журнал с того места, где был предыдущий. */
  private queue: Promise<unknown> = Promise.resolve();
  private readonly blockedPeers = new Set<string>();
  private readonly comparedAt = new Map<string, number>();
  /** Журналы других своих устройств, которые осталось сверить. */
  private readonly unverified: Uint8Array[] = [];
  private isBroken = false;
  private isClosed = false;
  private timer: number | undefined;

  constructor(
    private readonly owner: LogOwner,
    /** Память о журнале изменилась, ее пора сохранить. */
    private readonly onChange: () => void,
  ) {
    this.log = new owner.crypto.KeyLog();
  }

  /** Начинает проверять записи о самом себе в фоне. */
  watch(): void {
    const check = () => {
      this.checkOwn().catch(() => undefined);
    };
    check();
    this.timer = window.setInterval(check, OWN_CHECK_INTERVAL_MS);
  }

  close(): void {
    this.isClosed = true;
    window.clearInterval(this.timer);
    void this.queue.then(() => this.log.free());
  }

  memory(): Uint8Array {
    return this.log.memory();
  }

  /** Едет внутри сообщений: собеседник сверяет его со своим. */
  view(): Uint8Array {
    return this.log.view();
  }

  /** Бросает `KeysChangedError`, если писать этому человеку небезопасно. */
  assertUsable(peer: string): void {
    if (this.isBroken || this.blockedPeers.has(peer)) throw new KeysChangedError(peer);
  }

  /** Добавляет то, что запомнило другое устройство этого аккаунта. */
  absorb(memory: Uint8Array): Promise<void> {
    return this.enqueue(async () => {
      if (memory.length === 0) return;
      try {
        const view = this.log.absorb(memory);
        if (view.length > 0) this.unverified.push(view);
      } catch {
        this.block(this.owner.username);
      }
    });
  }

  /** Действующие ключи человека, подтвержденные журналом. */
  confirm(peer: string): Promise<Uint8Array> {
    return this.enqueue(async () => {
      const resp = await this.ask({ peer_username: peer });
      this.judge(this.log.check_peer(resp.public_keys, resp.key_log), peer);
      return resp.public_keys;
    });
  }

  /** Сверяет журнал с тем, который видел собеседник, когда писал сообщение. */
  comparePeer(peer: string, view: Uint8Array): void {
    const last = this.comparedAt.get(peer) ?? 0;
    const isRecent = Date.now() - last < COMPARE_INTERVAL_MS;
    if (isRecent || view.length === 0 || !this.log.needs_comparison(view)) return;
    this.comparedAt.set(peer, Date.now());
    this.enqueue(async () => {
      const verdict = await this.compare(view);
      // Представление прислал собеседник, поэтому закрывается только чат с ним
      if (verdict !== this.owner.crypto.LogVerdict.Honest) this.block(peer);
    }).catch(() => undefined);
  }

  private checkOwn(): Promise<void> {
    const { username, account, crypto: wasm } = this.owner;
    return this.enqueue(async () => {
      const resp = await this.ask({ peer_username: username });
      this.judge(this.log.check_owner(account, resp.key_log), username);
      for (let view = this.unverified.at(0); view; view = this.unverified.at(0)) {
        const verdict = await this.compare(view);
        this.judge(verdict, username);
        this.unverified.shift();
      }
      const steps = this.log.size() - 1;
      if (steps < 1) return;
      const audited = await this.owner.call({
        op: ClientWireOp.AuditKeyLog,
        log_epoch: randomBelow(steps),
      });
      if (this.log.audit(audited.key_log_audit) !== wasm.LogVerdict.Honest) this.block(username);
    });
  }

  private async compare(view: Uint8Array): Promise<LogVerdict> {
    const peerSize = this.owner.crypto.log_view_size(view);
    const resp = await this.ask({ peer_log_size: peerSize });
    const verdict = this.log.compare(view, resp.key_log);
    this.onChange();
    return verdict;
  }

  private ask(req: Partial<ClientWireRequest>): Promise<ClientWireResponse> {
    return this.owner.call({
      op: ClientWireOp.FetchKeyLog,
      known_log_size: this.log.size(),
      ...req,
    });
  }

  private judge(verdict: LogVerdict, username: string): void {
    const { LogVerdict: outcomes } = this.owner.crypto;
    if (verdict === outcomes.Honest) {
      this.onChange();
      return;
    }
    this.block(verdict === outcomes.WrongKeys ? username : this.owner.username);
    throw new KeysChangedError(username);
  }

  /** Подмена собственных ключей или самого журнала закрывает все чаты. */
  private block(username: string): void {
    if (username === this.owner.username) this.isBroken = true;
    else this.blockedPeers.add(username);
    window.dispatchEvent(new Event(KEYS_CHANGED_EVENT));
  }

  private enqueue<T>(work: () => Promise<T>): Promise<T> {
    const result = this.queue.then(() => {
      if (this.isClosed) throw new Error("сеанс закрыт");
      return work();
    });
    this.queue = result.catch(() => undefined);
    return result;
  }
}

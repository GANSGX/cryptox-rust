import { ClientError, KeysChangedError } from "../errors";
import { ClientWireOp, type ClientWireRequest, type ClientWireResponse } from "../protoWire";
import type { Account, Crypto, KeyLog, LogVerdict } from "./crypto";
import { PersistentCheck } from "./persistentCheck";

/** Событие `window`: проверка ключей закрыла один или все чаты. */
export const KEYS_CHANGED_EVENT = "cryptox:keys-changed";

/** Записи о самом себе проверяются при входе и дальше с этим шагом. */
const OWN_CHECK_INTERVAL_MS = 6 * 60 * 60 * 1000;
const COMPARE_INTERVAL_MS = 10 * 60 * 1000;
/** Проверка запомненных ключей. Такого имени у человека быть не может. */
const ALL_KEYS = "@keys";

export interface ConfirmedKeys {
  keys: Uint8Array;
  /** Поколение журнала, которое их подтвердило. */
  generation: number;
}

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
 * Проверяет сервер по открытому журналу ключей. Подмена ключей закрывает чат. Если сервер не
 * отвечает на проверку, она повторяется, а писать до ее конца нельзя: иначе нечестному серверу
 * хватило бы промолчать.
 */
export class KeyLogGuard {
  private readonly log: KeyLog;
  /** Запросы идут по одному: каждый ответ продолжает журнал с того места, где был предыдущий. */
  private queue: Promise<unknown> = Promise.resolve();
  private readonly blockedPeers = new Set<string>();
  private readonly comparedAt = new Map<string, number>();
  /** Проверки, которые еще не закончены. Ключ: собеседник или сам владелец. */
  private readonly pending = new Map<string, PersistentCheck>();
  /** Каким видел журнал собеседник в последнем сообщении. */
  private readonly peerViews = new Map<string, Uint8Array>();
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
    const check = () => this.pursue(this.owner.username, () => this.checkOwn());
    check();
    this.timer = window.setInterval(check, OWN_CHECK_INTERVAL_MS);
  }

  close(): void {
    this.isClosed = true;
    window.clearInterval(this.timer);
    this.pending.forEach((check) => check.stop());
    void this.queue.then(() => this.log.free());
  }

  memory(): Uint8Array {
    return this.log.memory();
  }

  /** Меняется после каждого восстановления сервера из копии. Ноль: журнала еще не видели. */
  generation(): number {
    return this.log.generation();
  }

  /** Едет внутри сообщений: собеседник сверяет его со своим. */
  view(): Uint8Array {
    return this.log.view();
  }

  /** Бросает `KeysChangedError`, если писать этому человеку небезопасно. */
  assertUsable(peer: string): void {
    if (this.isBroken || this.blockedPeers.has(peer)) throw new KeysChangedError(peer);
  }

  /** Дожидается начатых проверок. Бросает ошибку, если писать этому человеку небезопасно. */
  async settle(peer: string): Promise<void> {
    for (const name of [this.owner.username, peer]) {
      const isDone = (await this.pending.get(name)?.settle()) ?? true;
      if (!isDone) {
        throw new ClientError("Не удалось проверить ключи собеседника. Повторите отправку", true);
      }
    }
    this.assertUsable(peer);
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
  confirm(peer: string): Promise<ConfirmedKeys> {
    return this.enqueue(async () => {
      if (peer === this.owner.username) {
        await this.proveOwn();
        // Свои ключи лежат на устройстве, сервер на них не влияет
        return { keys: this.owner.account.key_chain(), generation: this.log.generation() };
      }
      const resp = await this.ask({ peer_username: peer });
      this.judge(this.log.check_peer(resp.public_keys, resp.key_log, Date.now()), peer);
      return { keys: resp.public_keys, generation: this.log.generation() };
    });
  }

  /** Повторяет проверку запомненных ключей, пока сервер на нее не ответит. */
  pursueKeys(work: () => Promise<void>): void {
    this.pursue(ALL_KEYS, work);
  }

  /** Сверяет журнал с тем, который видел собеседник, когда писал сообщение. */
  comparePeer(peer: string, view: Uint8Array): void {
    const last = this.comparedAt.get(peer) ?? 0;
    const isRecent = Date.now() - last < COMPARE_INTERVAL_MS;
    if (isRecent || view.length === 0 || !this.log.needs_comparison(view)) return;
    this.peerViews.set(peer, view);
    this.pursue(peer, () =>
      this.enqueue(async () => {
        const verdict = await this.compare(this.peerViews.get(peer) ?? view);
        // Представление прислал собеседник, поэтому закрывается только чат с ним
        if (verdict !== this.owner.crypto.LogVerdict.Honest) this.block(peer);
        this.comparedAt.set(peer, Date.now());
      }),
    );
  }

  /** Начинает проверку, если такая же еще не идет. */
  private pursue(name: string, work: () => Promise<void>): void {
    if (this.isClosed || this.pending.has(name)) return;
    const check = new PersistentCheck(work, () => this.pending.delete(name));
    this.pending.set(name, check);
    check.start();
  }

  private checkOwn(): Promise<void> {
    const { username } = this.owner;
    return this.enqueue(async () => {
      await this.proveOwn();
      for (let view = this.unverified.at(0); view; view = this.unverified.at(0)) {
        const verdict = await this.compare(view);
        this.judge(verdict, username);
        this.unverified.shift();
      }
      const steps = this.log.size() - 1;
      if (steps >= 1) await this.auditStep(randomBelow(steps));
    });
  }

  /** Все записи журнала о владельце сделаны им самим. */
  private async proveOwn(): Promise<void> {
    const { username, account } = this.owner;
    const resp = await this.ask({ peer_username: username });
    this.judge(this.log.check_owner(account, resp.key_log, Date.now()), username);
  }

  private async auditStep(epoch: number): Promise<void> {
    const { username } = this.owner;
    const resp = await this.owner.call({ op: ClientWireOp.AuditKeyLog, log_epoch: epoch });
    let view: Uint8Array;
    try {
      view = this.log.audit(epoch, resp.key_log_audit);
    } catch {
      this.block(username);
      throw new KeysChangedError(username);
    }
    // Пока шел запрос, журнал мог вырасти
    if (this.log.needs_comparison(view)) this.judge(await this.compare(view), username);
  }

  private async compare(view: Uint8Array): Promise<LogVerdict> {
    const peerSize = this.owner.crypto.log_view_size(view);
    const resp = await this.ask({ peer_log_size: peerSize });
    const verdict = this.log.compare(view, resp.key_log, Date.now());
    this.onChange();
    return verdict;
  }

  private ask(req: Partial<ClientWireRequest>): Promise<ClientWireResponse> {
    return this.owner.call({
      op: ClientWireOp.FetchKeyLog,
      known_log: this.log.known(),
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
  block(username: string): void {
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

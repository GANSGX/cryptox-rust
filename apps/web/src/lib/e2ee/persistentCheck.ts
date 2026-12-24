import { KeysChangedError } from "../errors";

/** Паузы между попытками в фоне, дальше с последним шагом. */
const RETRY_DELAYS_MS = [5_000, 30_000, 120_000, 600_000];
/** Сколько раз попробовать, пока человек ждет отправки. */
const URGENT_ATTEMPTS = 3;
const URGENT_PAUSE_MS = 400;

function pause(ms: number): Promise<void> {
  return new Promise((resolve) => {
    window.setTimeout(resolve, ms);
  });
}

/** Проверка, которая повторяется, пока сервер на нее не ответит. */
export class PersistentCheck {
  private failures = 0;
  private isDone = false;
  private isStopped = false;
  private timer: number | undefined;
  private running: Promise<void> | undefined;

  constructor(
    private readonly work: () => Promise<void>,
    private readonly onDone: () => void,
  ) {}

  start(): void {
    void this.attempt();
  }

  stop(): void {
    this.isStopped = true;
    window.clearTimeout(this.timer);
  }

  /** Проверяет сейчас, не дожидаясь очередной попытки. `false`: сервер так и не ответил. */
  async settle(): Promise<boolean> {
    for (let attempt = 0; attempt < URGENT_ATTEMPTS && !this.isDone; attempt += 1) {
      if (attempt > 0) await pause(URGENT_PAUSE_MS);
      await this.attempt();
    }
    return this.isDone;
  }

  /** Одновременные вызовы ждут одну и ту же попытку. */
  private attempt(): Promise<void> {
    if (this.isDone || this.isStopped) return Promise.resolve();
    this.running ??= this.run().finally(() => {
      this.running = undefined;
    });
    return this.running;
  }

  private async run(): Promise<void> {
    window.clearTimeout(this.timer);
    try {
      await this.work();
    } catch (err) {
      // Подмена ключей: это тоже ответ, чат уже закрыт
      if (!(err instanceof KeysChangedError)) {
        this.scheduleRetry();
        return;
      }
    }
    this.isDone = true;
    this.onDone();
  }

  private scheduleRetry(): void {
    if (this.isStopped) return;
    const delay = RETRY_DELAYS_MS[Math.min(this.failures, RETRY_DELAYS_MS.length - 1)];
    this.failures += 1;
    this.timer = window.setTimeout(() => void this.attempt(), delay);
  }
}

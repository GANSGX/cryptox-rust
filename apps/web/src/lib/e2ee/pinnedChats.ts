import type { PrivateData } from "../proto/payloadSchema";
import { serverNow } from "../serverClock";

type SavedPins = Pick<PrivateData, "pinned_chats" | "pinned_at_ms">;

/**
 * Закреплённые чаты. Лежат среди личных данных аккаунта, поэтому одинаковы на всех устройствах,
 * а сервер не знает, кого человек закрепил.
 */
export class PinnedChats {
  private names: readonly string[] = [];
  private changedAtMs = 0;
  private readonly listeners = new Set<() => void>();

  constructor(private readonly onToggle: () => void) {}

  /** Сверху вниз. Пока ничего не изменилось, это один и тот же список. */
  readonly list = (): readonly string[] => this.names;

  readonly subscribe = (listener: () => void): (() => void) => {
    this.listeners.add(listener);
    return () => this.listeners.delete(listener);
  };

  /** Закрепляет чат выше остальных или открепляет. */
  toggle(username: string): void {
    const isPinned = this.names.includes(username);
    const others = this.names.filter((name) => name !== username);
    this.replace(isPinned ? others : [username, ...others], Math.max(serverNow(), this.changedAtMs + 1));
    this.onToggle();
  }

  /** Список с другого устройства. Действует тот, что новее. */
  merge({ pinned_chats, pinned_at_ms }: SavedPins): void {
    if (pinned_at_ms > this.changedAtMs) this.replace(pinned_chats, pinned_at_ms);
  }

  data(): SavedPins {
    return { pinned_chats: [...this.names], pinned_at_ms: this.changedAtMs };
  }

  private replace(names: readonly string[], changedAtMs: number): void {
    this.names = names;
    this.changedAtMs = changedAtMs;
    this.listeners.forEach((notify) => notify());
  }
}

import type { ClientDecryptedMessageItem } from "../../lib/protoWire";

/** Чем модули отправляют сообщение, не зная, как устроена лента. */
export interface MessageSending {
  /** Сообщение сразу появляется в ленте и в списке чатов. */
  beginSending(peer: string, message: ClientDecryptedMessageItem): void;
  finishSending(peer: string, pendingId: string, sentId: string): Promise<void>;
  failSending(peer: string, pendingId: string, reason: string): void;
  /** Человек удалил сообщение, пока оно отправлялось. */
  cancelSending(peer: string, pendingId: string, forEveryone: boolean): void;
  isCancelled(pendingId: string): boolean;
}

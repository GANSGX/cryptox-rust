import { useState } from "react";
import { fetchOwnName } from "../../lib/accountApi";
import { sendMessage } from "../../lib/chatApi";
import { errorText } from "../../lib/errors";
import type { ClientDecryptedMessageItem } from "../../lib/protoWire";
import type { FileMessage } from "../attachments/useAttachmentSender";
import { createPendingMessage } from "../shared/messageList";
import type { MessageSending } from "../shared/messageSending";
import { forwardedFile } from "./forwardedFile";

interface Forward {
  message: ClientDecryptedMessageItem;
  fromPeer: string;
}

export interface UseForwardingParams {
  activeUsername: string;
  selectedPeer: string;
  sending: MessageSending;
  uploadAndSend: (file: FileMessage) => Promise<boolean>;
  displayNameOf: (username: string) => string;
  onOpenChat: (peer: string) => void;
  onSaved: () => void;
}

/**
 * Пересылка как в Telegram: сначала выбирают чат, потом в нём видно, что будет переслано, и можно
 * добавить свой текст. В «Избранное» сообщение уходит сразу.
 */
export function useForwarding({
  activeUsername,
  selectedPeer,
  sending,
  uploadAndSend,
  displayNameOf,
  onOpenChat,
  onSaved,
}: UseForwardingParams) {
  /** Сообщение, для которого выбирают чат. */
  const [picking, setPicking] = useState<Forward | null>(null);
  const [draft, setDraft] = useState<(Forward & { toPeer: string }) | null>(null);
  const message = draft?.toPeer === selectedPeer ? draft.message : null;

  /** Имя первого автора: при повторной пересылке оно сохраняется. */
  const authorOf = (item: ClientDecryptedMessageItem): string | Promise<string> => {
    if (item.forwarded_from) return item.forwarded_from;
    return item.sender_username === activeUsername
      ? fetchOwnName()
      : displayNameOf(item.sender_username);
  };

  /** `false`: сообщение не ушло, причину человек уже видит. */
  const forward = async (item: Forward, toPeer: string): Promise<boolean> => {
    const text = {
      decrypted_text: item.message.decrypted_text,
      forwarded_from: await authorOf(item.message),
    };
    const file = forwardedFile(item.fromPeer, item.message, text);
    const pending = createPendingMessage(activeUsername, null, file?.preview ?? text);
    if (file) return uploadAndSend({ ...file, peer: toPeer, pending });
    sending.beginSending(toPeer, pending);
    try {
      const sentId = await sendMessage(toPeer, text);
      void sending.finishSending(toPeer, pending.message_id, sentId);
      return true;
    } catch (err) {
      sending.failSending(toPeer, pending.message_id, errorText(err, "Не удалось переслать сообщение"));
      return false;
    }
  };

  const chooseChat = async (toPeer: string) => {
    if (!picking) return;
    setPicking(null);
    if (toPeer === activeUsername) {
      if (await forward(picking, toPeer)) onSaved();
      return;
    }
    setDraft({ ...picking, toPeer });
    onOpenChat(toPeer);
  };

  /** Отправляет то, что ждёт пересылки в открытом чате. */
  const sendDraft = async () => {
    if (!draft || !message) return;
    setDraft(null);
    await forward(draft, draft.toPeer);
  };

  return {
    isPicking: picking !== null,
    startPicking: (item: ClientDecryptedMessageItem) =>
      setPicking({ message: item, fromPeer: selectedPeer }),
    stopPicking: () => setPicking(null),
    chooseChat,
    /** Сообщение, которое ждёт пересылки в открытом чате. */
    message,
    isOwnMessage: message?.sender_username === activeUsername && !message.forwarded_from,
    cancel: () => setDraft(null),
    sendDraft,
  };
}

export type Forwarding = ReturnType<typeof useForwarding>;

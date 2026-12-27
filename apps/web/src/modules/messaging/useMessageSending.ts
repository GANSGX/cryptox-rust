import { useCallback, useMemo, useRef } from "react";
import { deleteMessage } from "../../lib/chatApi";
import { errorText } from "../../lib/errors";
import type { ClientDecryptedMessageItem } from "../../lib/protoWire";
import type { MessageSending } from "../shared/messageSending";
import type { useChatHistory } from "./useChatHistory";
import type { useChatList } from "./useChatList";

type History = ReturnType<typeof useChatHistory>;
type ChatList = ReturnType<typeof useChatList>;

/** Путь сообщения от нажатия кнопки до ответа сервера. */
export function useMessageSending(
  { appendPending, confirmPending, removeMessage }: History,
  { noteSending, forgetSending, scheduleRefresh }: ChatList,
  onError: (message: string) => void,
): MessageSending {
  /** Удалённые до ответа сервера. Значение: удалять ли у собеседника. */
  const cancelledRef = useRef(new Map<string, boolean>());

  /** Сообщение сразу появляется в ленте и в списке чатов. */
  const beginSending = useCallback(
    (peer: string, message: ClientDecryptedMessageItem) => {
      appendPending(peer, message);
      noteSending(peer, message);
    },
    [appendPending, noteSending],
  );

  const finishSending = useCallback(
    async (peer: string, pendingId: string, sentId: string) => {
      const forEveryone = cancelledRef.current.get(pendingId);
      if (forEveryone !== undefined) {
        try {
          await deleteMessage(peer, sentId, forEveryone);
        } catch (err) {
          onError(errorText(err, "Не удалось удалить сообщение"));
        }
      }
      scheduleRefresh();
      await confirmPending(peer, pendingId, sentId);
    },
    [confirmPending, onError, scheduleRefresh],
  );

  const isCancelled = useCallback((pendingId: string) => cancelledRef.current.has(pendingId), []);

  const failSending = useCallback(
    (peer: string, pendingId: string, reason: string) => {
      if (isCancelled(pendingId)) return;
      removeMessage(peer, pendingId);
      forgetSending(peer);
      onError(reason);
    },
    [forgetSending, isCancelled, onError, removeMessage],
  );

  /** Человек удалил сообщение, пока оно отправлялось. */
  const cancelSending = useCallback(
    (peer: string, pendingId: string, forEveryone: boolean) => {
      cancelledRef.current.set(pendingId, forEveryone);
      forgetSending(peer);
    },
    [forgetSending],
  );

  return useMemo(
    () => ({ beginSending, finishSending, failSending, cancelSending, isCancelled }),
    [beginSending, finishSending, failSending, cancelSending, isCancelled],
  );
}

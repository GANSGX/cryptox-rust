import { formatMessageSummaryLabel } from "../shared/chatFormatters";
import type { ComposeAction } from "./ComposeBanner";
import type { useChatMessageActions } from "./useChatMessageActions";
import type { Forwarding } from "./useForwarding";

/** Что показать над полем ввода. Правка важнее пересылки, пересылка важнее ответа. */
export function composeAction(
  { editingMessage, replyingToMessage }: ReturnType<typeof useChatMessageActions>,
  { message: forwarded, isOwnMessage }: Forwarding,
  nameOf: (username: string) => string,
): ComposeAction | null {
  if (editingMessage) {
    const text = formatMessageSummaryLabel(editingMessage);
    return { kind: "edit", title: "Редактирование сообщения", text };
  }
  if (forwarded) {
    const author = forwarded.forwarded_from || nameOf(forwarded.sender_username);
    const title = isOwnMessage ? "Переслать своё сообщение" : `Переслать сообщение от ${author}`;
    return { kind: "forward", title, text: formatMessageSummaryLabel(forwarded) };
  }
  if (replyingToMessage) {
    const title = `В ответ ${nameOf(replyingToMessage.sender_username)}`;
    return { kind: "reply", title, text: formatMessageSummaryLabel(replyingToMessage) };
  }
  return null;
}

import React, { useMemo } from "react";
import { type ClientDecryptedMessageItem } from "../../lib/protoWire";
import { cn } from "../../lib/utils";
import {
  formatMessageSummaryLabel,
  getReplyQuoteClasses,
  stripVoiceEmojiPrefix,
} from "../shared/chatFormatters";

export interface ReplyQuoteProps {
  message: ClientDecryptedMessageItem;
  /** Лента: в ней ищется сообщение, на которое ответили. */
  loadedMessages: ClientDecryptedMessageItem[];
  isMine: boolean;
  isDark: boolean;
  resolveSenderDisplayName: (uname: string) => string;
  onClick: (messageId: string) => void;
}

/**
 * Цитата над ответом. Ее текст прислал собеседник и мог вписать что угодно, поэтому
 * загруженное сообщение показывается таким, каким оно было на самом деле.
 */
export const ReplyQuote: React.FC<ReplyQuoteProps> = ({
  message,
  loadedMessages,
  isMine,
  isDark,
  resolveSenderDisplayName,
  onClick,
}) => {
  const originalId = message.reply_to_message_id;
  const original = useMemo(
    () => loadedMessages.find((loaded) => loaded.message_id === originalId),
    [loadedMessages, originalId],
  );
  const sender = original?.sender_username ?? message.reply_to_sender;
  const text = original ? formatMessageSummaryLabel(original) : message.reply_to_text;
  return (
    <button
      type="button"
      onClick={(ev) => {
        ev.stopPropagation();
        onClick(originalId);
      }}
      className={cn(
        "mb-1.5 flex w-full flex-col rounded-r-lg border-l-2 py-1 pr-2.5 pl-2.5 text-left transition-colors cursor-pointer",
        getReplyQuoteClasses(isMine, isDark),
      )}
    >
      <span
        className={cn(
          "truncate text-[13px] font-semibold leading-tight",
          isMine ? "text-sky-200" : "text-sky-400",
        )}
      >
        {resolveSenderDisplayName(sender)}
      </span>
      <span
        className={cn(
          "truncate text-[13.5px] leading-snug",
          isMine ? "text-sky-100/85" : "text-zinc-400",
        )}
      >
        {stripVoiceEmojiPrefix(text)}
      </span>
    </button>
  );
};

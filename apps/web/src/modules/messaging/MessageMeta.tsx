import React from "react";
import { Check, CheckCheck } from "lucide-react";
import type { ClientDecryptedMessageItem } from "../../lib/protoWire";
import { cn } from "../../lib/utils";
import { formatShortTime } from "../shared/chatFormatters";

export interface MessageMetaProps {
  message: ClientDecryptedMessageItem;
  isMine: boolean;
  className?: string;
}

/** Время, пометка о правке и отметка о прочтении в углу сообщения. */
export const MessageMeta: React.FC<MessageMetaProps> = ({ message, isMine, className }) => (
  <span
    className={cn(
      "inline-flex select-none items-center gap-1 text-[11.5px] leading-none",
      isMine ? "text-sky-100/75" : "text-zinc-400",
      className,
    )}
  >
    {message.is_edited && <span className="italic opacity-80">изм.</span>}
    <span>{formatShortTime(message.timestamp_ms)}</span>
    {isMine && message.is_read_by_peer && (
      <span title="Прочитано" className="inline-flex">
        <CheckCheck className="h-4 w-4 text-sky-300" />
      </span>
    )}
    {isMine && !message.is_read_by_peer && (
      <span title="Отправлено" className="inline-flex">
        <Check className="h-4 w-4 opacity-75" />
      </span>
    )}
  </span>
);

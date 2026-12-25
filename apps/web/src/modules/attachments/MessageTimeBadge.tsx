import React from "react";
import { Check, CheckCheck } from "lucide-react";
import type { ClientDecryptedMessageItem } from "../../lib/protoWire";
import { cn } from "../../lib/utils";
import { formatShortTime } from "../messaging/chatFormatters";

export interface MessageTimeBadgeProps {
  message: ClientDecryptedMessageItem;
  isMine: boolean;
  overImage?: boolean;
}

/** Время, пометка «изм.» и галочки сообщения с вложением. */
export const MessageTimeBadge: React.FC<MessageTimeBadgeProps> = ({
  message,
  isMine,
  overImage = false,
}) => {
  let toneClass = "text-zinc-400";
  if (overImage) {
    toneClass = "rounded-full bg-black/52 px-2 py-0.5 text-white backdrop-blur-md";
  } else if (isMine) {
    toneClass = "text-sky-100/75";
  }

  let readIcon: React.ReactNode = null;
  if (isMine) {
    readIcon = message.is_read_by_peer ? (
      <CheckCheck
        className={cn("h-3.5 w-3.5", overImage ? "text-white" : "text-sky-300")}
      />
    ) : (
      <Check className="h-3.5 w-3.5 opacity-80" />
    );
  }

  return (
    <span
      className={cn(
        "inline-flex shrink-0 select-none items-center gap-1 text-[11.5px] leading-none",
        toneClass,
      )}
    >
      {message.is_edited && <span className="italic opacity-80">изм.</span>}
      <span>{formatShortTime(message.timestamp_ms)}</span>
      {readIcon}
    </span>
  );
};

/** Подпись под вложением вместе со временем. */
export const AttachmentCaption: React.FC<{
  message: ClientDecryptedMessageItem;
  isMine: boolean;
  className: string;
}> = ({ message, isMine, className }) => (
  <div className={cn("text-[15px] leading-[1.35] whitespace-pre-wrap break-words", className)}>
    <span>{message.decrypted_text.trim()}</span>
    <span className="float-right mt-1.5 ml-2.5 translate-y-[2px]">
      <MessageTimeBadge message={message} isMine={isMine} />
    </span>
  </div>
);

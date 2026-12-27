import React from "react";
import { Check, CheckCheck, Pin } from "lucide-react";
import type { ClientDirectoryPeer } from "../../lib/protoWire";
import { cn } from "../../lib/utils";
import { ChatAvatar } from "../shared/ChatAvatar";
import { formatShortTime, type PeerChatSummary } from "../shared/chatFormatters";

export interface ChatListRowProps {
  isDark: boolean;
  chat: ClientDirectoryPeer;
  summary: PeerChatSummary | undefined;
  isSaved: boolean;
  isPinned: boolean;
  isSelected: boolean;
  isTyping: boolean;
  isRecordingVoice: boolean;
  onSelect: () => void;
  onContextMenu: (ev: React.MouseEvent) => void;
}

function rowTone(isSelected: boolean, isDark: boolean): string {
  if (isSelected) return "bg-[#2b5278] text-white";
  return isDark ? "text-zinc-200 hover:bg-zinc-800/45" : "text-zinc-800 hover:bg-zinc-100";
}

function onlineDotBorder(isSelected: boolean, isDark: boolean): string {
  if (isSelected) return "border-[#2b5278]";
  return isDark ? "border-[#15151b]" : "border-white";
}

/** Вторая строка: чем занят собеседник либо последнее сообщение. */
function subtitle({ chat, summary, isSaved, isTyping, isRecordingVoice }: ChatListRowProps) {
  if (isRecordingVoice) return { text: "записывает голосовое...", isActivity: true };
  if (isTyping) return { text: "печатает...", isActivity: true };
  const fallback = isSaved ? "" : `@${chat.username}`;
  return { text: summary?.lastText || fallback, isActivity: false };
}

function subtitleTone(isActivity: boolean, isSelected: boolean): string {
  if (isActivity) return cn("font-medium", isSelected ? "text-sky-200" : "text-sky-400");
  return isSelected ? "text-sky-100/85" : "text-zinc-500";
}

export const ChatListRow: React.FC<ChatListRowProps> = (props) => {
  const { isDark, chat, summary, isSaved, isPinned, isSelected, onSelect, onContextMenu } = props;
  const unread = isSelected ? 0 : chat.unread_count;
  const { text, isActivity } = subtitle(props);
  const ReceiptIcon = summary?.isReadByPeer ? CheckCheck : Check;
  const receiptTone = summary?.isReadByPeer ? "text-sky-400" : "text-zinc-500";

  return (
    <button
      type="button"
      onClick={onSelect}
      onContextMenu={onContextMenu}
      className={cn(
        "flex w-full items-center gap-3 rounded-2xl px-3 py-2.5 text-left transition-colors cursor-pointer",
        rowTone(isSelected, isDark),
      )}
    >
      <ChatAvatar
        username={chat.username}
        displayName={chat.display_name}
        isSaved={isSaved}
        className="h-[52px] w-[52px] text-[16px]"
      >
        {chat.is_online && !isSaved && (
          <span
            className={cn(
              "absolute right-0 bottom-0 h-3.5 w-3.5 rounded-full border-2 bg-emerald-500",
              onlineDotBorder(isSelected, isDark),
            )}
          />
        )}
      </ChatAvatar>

      <div className="min-w-0 flex-1">
        <div className="flex items-center justify-between gap-2">
          <span className="truncate text-[15.5px] font-semibold">{chat.display_name}</span>
          <div className="flex shrink-0 items-center gap-1 text-[12px]">
            {summary?.isMine && !isSaved && (
              <ReceiptIcon className={cn("h-4 w-4", isSelected ? "text-sky-200" : receiptTone)} />
            )}
            {summary?.timestampMs ? (
              <span className={isSelected ? "text-sky-100/80" : "text-zinc-500"}>
                {formatShortTime(summary.timestampMs)}
              </span>
            ) : null}
          </div>
        </div>

        <div className="mt-0.5 flex min-h-[21px] items-center justify-between gap-2">
          <span className={cn("truncate text-[14px]", subtitleTone(isActivity, isSelected))}>
            {text}
          </span>
          {unread > 0 && (
            <span
              className={cn(
                "flex h-[22px] min-w-[22px] shrink-0 items-center justify-center rounded-full px-1.5 text-[12px] font-bold",
                isSelected ? "bg-white text-[#2b5278]" : "bg-sky-500 text-white",
              )}
            >
              {unread > 99 ? "99+" : unread}
            </span>
          )}
          {unread === 0 && isPinned && (
            <span title="Закреплён" className="inline-flex shrink-0">
              <Pin
                className={cn(
                  "h-4 w-4 rotate-45 fill-current",
                  isSelected ? "text-sky-100/80" : "text-zinc-500",
                )}
              />
            </span>
          )}
        </div>
      </div>
    </button>
  );
};

import React from "react";
import { Bookmark } from "lucide-react";
import { cn } from "../../lib/utils";
import { avatarGradientFor, getInitials } from "./chatFormatters";
import { SERVICE_CHAT } from "./serviceChat";

export interface ChatAvatarProps {
  username: string;
  displayName: string;
  /** Чат с самим собой: вместо букв закладка. */
  isSaved: boolean;
  className: string;
  /** Точка «в сети». */
  children?: React.ReactNode;
}

function avatarTone(username: string, isSaved: boolean): string {
  if (isSaved) return "from-sky-400 to-sky-600";
  return username === SERVICE_CHAT ? "from-sky-500 to-sky-500" : avatarGradientFor(username);
}

function avatarText(username: string, displayName: string): string {
  return username === SERVICE_CHAT ? displayName[0] : getInitials(displayName || username);
}

export const ChatAvatar: React.FC<ChatAvatarProps> = ({
  username,
  displayName,
  isSaved,
  className,
  children,
}) => (
  <span
    className={cn(
      "relative flex shrink-0 items-center justify-center rounded-full bg-gradient-to-br font-bold text-white shadow-xs",
      avatarTone(username, isSaved),
      className,
    )}
  >
    {isSaved ? (
      <Bookmark className="h-[44%] w-[44%] fill-current" />
    ) : (
      avatarText(username, displayName)
    )}
    {children}
  </span>
);

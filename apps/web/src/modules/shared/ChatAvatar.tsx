import React from "react";
import { Bookmark } from "lucide-react";
import { cn } from "../../lib/utils";
import { avatarGradientFor, getInitials } from "./chatFormatters";

export interface ChatAvatarProps {
  username: string;
  displayName: string;
  /** Чат с самим собой: вместо букв закладка. */
  isSaved: boolean;
  className: string;
  /** Точка «в сети». */
  children?: React.ReactNode;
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
      isSaved ? "from-sky-400 to-sky-600" : avatarGradientFor(username),
      className,
    )}
  >
    {isSaved ? (
      <Bookmark className="h-[44%] w-[44%] fill-current" />
    ) : (
      getInitials(displayName || username)
    )}
    {children}
  </span>
);

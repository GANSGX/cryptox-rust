import React from "react";
import { ShieldAlert } from "lucide-react";
import { cn } from "../../lib/utils";

export interface ChatBlockedNoticeProps {
  isDark: boolean;
  peerDisplayName: string;
}

/** Показывается вместо переписки, если сервер выдал чужие ключи собеседника. */
export const ChatBlockedNotice: React.FC<ChatBlockedNoticeProps> = ({
  isDark,
  peerDisplayName,
}) => (
  <div className="relative z-10 flex flex-1 items-center justify-center p-6">
    <div
      role="alert"
      className={cn(
        "max-w-[420px] rounded-2xl border p-5 text-center shadow-2xl",
        isDark
          ? "border-rose-500/40 bg-[#1f1418] text-zinc-100"
          : "border-rose-300 bg-white text-zinc-900",
      )}
    >
      <ShieldAlert className="mx-auto h-9 w-9 text-rose-400" />
      <h3 className="mt-3 text-[16px] font-semibold">Чат заблокирован</h3>
      <p
        className={cn(
          "mt-2 text-[13.5px] leading-relaxed",
          isDark ? "text-zinc-300" : "text-zinc-600",
        )}
      >
        Ключи шифрования {peerDisplayName} отличаются от прежних. Возможно, кто-то пытается
        читать переписку. Писать сюда нельзя: свяжитесь с собеседником другим способом.
      </p>
    </div>
  </div>
);

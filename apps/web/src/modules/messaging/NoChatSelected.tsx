import React from "react";
import { cn } from "../../lib/utils";

export const NoChatSelected: React.FC<{ isDark: boolean }> = ({ isDark }) => (
  <div className="relative z-10 flex flex-1 items-center justify-center p-6">
    <div
      className={cn(
        "rounded-full px-4 py-1.5 text-xs font-medium shadow-lg backdrop-blur-md",
        isDark
          ? "bg-[#352942]/75 text-purple-100/90"
          : "border border-zinc-200/90 bg-white/90 text-zinc-700",
      )}
    >
      Выберите, кому хотели бы написать
    </div>
  </div>
);

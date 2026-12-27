import React, { useEffect, useRef, useState } from "react";
import { AnimatePresence, motion } from "framer-motion";
import { Menu, Moon, Settings as SettingsIcon } from "lucide-react";
import { cn } from "../../lib/utils";
import { ChatAvatar } from "../shared/ChatAvatar";
import type { Settings } from "./useSettings";

export interface MainMenuProps {
  isDark: boolean;
  settings: Settings;
  onToggleTheme: (ev: React.MouseEvent<HTMLButtonElement>) => void;
}

/** Кнопка слева от поиска и меню под ней. */
export const MainMenu: React.FC<MainMenuProps> = ({ isDark, settings, onToggleTheme }) => {
  const [isOpen, setIsOpen] = useState(false);
  const rootRef = useRef<HTMLDivElement>(null);
  const { username, name } = settings.account;
  const rowTone = isDark ? "hover:bg-white/[0.08]" : "hover:bg-zinc-100";

  useEffect(() => {
    if (!isOpen) return undefined;
    const handleKeyDown = (ev: KeyboardEvent) => {
      if (ev.key !== "Escape") return;
      // Слой под меню остаётся открытым
      ev.stopImmediatePropagation();
      setIsOpen(false);
    };
    const handlePress = (ev: PointerEvent) => {
      if (!rootRef.current?.contains(ev.target as Node)) setIsOpen(false);
    };
    window.addEventListener("keydown", handleKeyDown, true);
    window.addEventListener("pointerdown", handlePress, true);
    return () => {
      window.removeEventListener("keydown", handleKeyDown, true);
      window.removeEventListener("pointerdown", handlePress, true);
    };
  }, [isOpen]);

  const openScreen = (screen: "main" | "profile") => {
    setIsOpen(false);
    settings.open(screen);
  };

  return (
    <div ref={rootRef} className="relative shrink-0">
      <button
        type="button"
        onClick={() => setIsOpen((shown) => !shown)}
        aria-label="Меню"
        aria-expanded={isOpen}
        className={cn(
          "flex h-10 w-10 items-center justify-center rounded-full transition-colors cursor-pointer",
          isDark ? "text-zinc-300 hover:bg-zinc-800/70" : "text-zinc-600 hover:bg-zinc-100",
        )}
      >
        <Menu className="h-5 w-5" />
      </button>
      <AnimatePresence>
        {isOpen && (
          <motion.div
            key="main-menu"
            initial={{ opacity: 0, scale: 0.94, y: -6 }}
            animate={{ opacity: 1, scale: 1, y: 0 }}
            exit={{ opacity: 0, scale: 0.96, y: -4 }}
            transition={{ type: "spring", stiffness: 460, damping: 32, mass: 0.6 }}
            className={cn(
              "absolute top-12 left-0 z-30 w-[272px] origin-top-left rounded-[18px] border p-1.5 shadow-2xl select-none",
              isDark
                ? "border-zinc-800/85 bg-[#1c1c24] text-zinc-100"
                : "border-zinc-200/90 bg-white text-zinc-800",
            )}
          >
            <button
              type="button"
              onClick={() => openScreen("profile")}
              className={cn(
                "flex w-full items-center gap-3 rounded-[13px] px-2.5 py-2 text-left transition-colors cursor-pointer",
                rowTone,
              )}
            >
              <ChatAvatar
                username={username}
                displayName={name}
                isSaved={false}
                className="h-11 w-11 text-[15px]"
              />
              <span className="min-w-0 flex-1">
                <span className="block truncate text-[15px] font-semibold">{name}</span>
                <span className="block truncate text-[12.5px] text-zinc-500">@{username}</span>
              </span>
            </button>
            <div className={cn("mx-2.5 my-1.5 h-px", isDark ? "bg-zinc-800" : "bg-zinc-200")} />
            <button
              type="button"
              onClick={() => openScreen("main")}
              className={cn(
                "flex w-full items-center gap-3.5 rounded-[13px] px-3 py-2.5 text-left text-[14.5px] font-medium transition-colors cursor-pointer",
                rowTone,
              )}
            >
              <SettingsIcon className="h-5 w-5 shrink-0 stroke-[1.8]" />
              Настройки
            </button>
            <button
              type="button"
              role="switch"
              aria-checked={isDark}
              onClick={onToggleTheme}
              className={cn(
                "flex w-full items-center gap-3.5 rounded-[13px] px-3 py-2.5 text-left text-[14.5px] font-medium transition-colors cursor-pointer",
                rowTone,
              )}
            >
              <Moon className="h-5 w-5 shrink-0 stroke-[1.8]" />
              <span className="flex-1">Тёмная тема</span>
              <span
                className={cn(
                  "flex h-[22px] w-[38px] items-center rounded-full p-[3px] transition-colors",
                  isDark ? "justify-end bg-sky-500" : "justify-start bg-zinc-300",
                )}
              >
                <span className="h-4 w-4 rounded-full bg-white shadow" />
              </span>
            </button>
          </motion.div>
        )}
      </AnimatePresence>
    </div>
  );
};

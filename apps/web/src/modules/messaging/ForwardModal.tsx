import React, { useState } from "react";
import { AnimatePresence, motion } from "framer-motion";
import { Search, X } from "lucide-react";
import type { ClientDirectoryPeer } from "../../lib/protoWire";
import { cn } from "../../lib/utils";
import { ChatAvatar } from "../shared/ChatAvatar";
import { matchesChat } from "./chatOrder";

export interface ForwardModalProps {
  isDark: boolean;
  isOpen: boolean;
  activeUsername: string;
  chats: ClientDirectoryPeer[];
  onChoose: (username: string) => void;
  onCancel: () => void;
}

const PANEL_SPRING = { type: "spring" as const, stiffness: 460, damping: 32, mass: 0.7 };

const ForwardDialog: React.FC<Omit<ForwardModalProps, "isOpen">> = ({
  isDark,
  activeUsername,
  chats,
  onChoose,
  onCancel,
}) => {
  const [query, setQuery] = useState("");
  const isSaved = (chat: ClientDirectoryPeer) => chat.username === activeUsername;
  const found = chats.filter((chat) => matchesChat(chat, query));
  // «Избранное» всегда первое: туда пересылают чаще всего
  const ordered = [...found.filter(isSaved), ...found.filter((chat) => !isSaved(chat))];

  return (
    <motion.div
      initial={{ opacity: 0 }}
      animate={{ opacity: 1 }}
      exit={{ opacity: 0 }}
      transition={{ duration: 0.16 }}
      className="fixed inset-0 z-50 flex items-center justify-center p-4 select-none"
    >
      <button
        type="button"
        aria-label="Закрыть окно пересылки"
        onClick={onCancel}
        className="absolute inset-0 cursor-default bg-black/60 backdrop-blur-sm"
      />
      <motion.div
        role="dialog"
        aria-modal="true"
        aria-labelledby="forward-title"
        initial={{ opacity: 0, scale: 0.92, y: 14 }}
        animate={{ opacity: 1, scale: 1, y: 0 }}
        exit={{ opacity: 0, scale: 0.94, y: 10 }}
        transition={PANEL_SPRING}
        className={cn(
          "relative z-10 flex h-[520px] max-h-full w-[380px] max-w-full flex-col rounded-[22px] border pt-4 shadow-2xl",
          isDark
            ? "border-zinc-800/90 bg-[#17171f] text-zinc-100"
            : "border-zinc-200 bg-white text-zinc-900",
        )}
      >
        <div className="flex items-center justify-between px-5">
          <h3 id="forward-title" className="text-[17px] leading-6 font-semibold">
            Переслать
          </h3>
          <button
            type="button"
            aria-label="Закрыть"
            onClick={onCancel}
            className={cn(
              "-mr-1.5 flex h-8 w-8 items-center justify-center rounded-full text-zinc-400 transition-colors cursor-pointer",
              isDark ? "hover:bg-white/[0.08]" : "hover:bg-zinc-100",
            )}
          >
            <X className="h-[18px] w-[18px]" />
          </button>
        </div>

        <div className="relative mx-3 mt-3">
          <Search className="pointer-events-none absolute top-1/2 left-4 h-[18px] w-[18px] -translate-y-1/2 text-zinc-400" />
          <input
            type="text"
            autoFocus
            value={query}
            onChange={(ev) => setQuery(ev.target.value)}
            placeholder="Кому переслать"
            aria-label="Кому переслать"
            className={cn(
              "h-10 w-full rounded-full border pr-4 pl-11 text-[14.5px] outline-none transition-colors",
              isDark
                ? "border-zinc-800/90 bg-[#202028] placeholder:text-zinc-400 focus:border-zinc-700"
                : "border-zinc-200/80 bg-zinc-100 placeholder:text-zinc-400 focus:border-zinc-300 focus:bg-white",
            )}
          />
        </div>

        <div className="mt-2 min-h-0 flex-1 overflow-y-auto px-3 pb-3">
          {ordered.map((chat) => (
            <button
              key={chat.username}
              type="button"
              onClick={() => onChoose(chat.username)}
              className={cn(
                "flex w-full items-center gap-3 rounded-2xl px-2.5 py-2 text-left transition-colors cursor-pointer",
                isDark ? "hover:bg-zinc-800/45" : "hover:bg-zinc-100",
              )}
            >
              <ChatAvatar
                username={chat.username}
                displayName={chat.display_name}
                isSaved={isSaved(chat)}
                className="h-11 w-11 text-[14px]"
              />
              <span className="min-w-0 flex-1 truncate text-[15px] font-semibold">
                {chat.display_name}
              </span>
            </button>
          ))}
          {ordered.length === 0 && (
            <p className="pt-10 text-center text-[14px] text-zinc-500">Ничего не найдено</p>
          )}
        </div>
      </motion.div>
    </motion.div>
  );
};

/** Выбор чата для пересылки. Выглядит так же, как остальные окна. */
export const ForwardModal: React.FC<ForwardModalProps> = ({ isOpen, ...dialog }) => (
  <AnimatePresence>{isOpen && <ForwardDialog key="forward" {...dialog} />}</AnimatePresence>
);

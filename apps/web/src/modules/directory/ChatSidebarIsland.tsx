import React, { useCallback, useState } from "react";
import { motion } from "framer-motion";
import { Pin, PinOff, Search, X } from "lucide-react";
import { type ClientDirectoryPeer } from "../../lib/protoWire";
import { cn } from "../../lib/utils";
import emptyChatsMascotUrl from "../../assets/empty-chats-mascot.webp";
import type { PeerChatSummary } from "../shared/chatFormatters";
import { ContextMenu, type MenuPosition } from "../shared/ContextMenu";
import { ChatListRow } from "./ChatListRow";

export interface ChatSidebarIslandProps {
  isDark: boolean;
  /** Кнопка меню слева от поиска. */
  menu: React.ReactNode;
  /** Открытый поверх списка экран. */
  overlay: React.ReactNode;
  isCovered: boolean;
  activeUsername: string;
  searchQuery: string;
  selectedPeer: string;
  visibleChats: ClientDirectoryPeer[];
  /** Чаты, где уже есть переписка: закреплять можно только их. */
  chatNames: string[];
  pinnedNames: readonly string[];
  isInitialChatsLoaded: boolean;
  chatSummaries: Record<string, PeerChatSummary>;
  peerTyping: Record<string, number>;
  peerRecordingVoice: Record<string, number>;
  onChangeSearchQuery: (q: string) => void;
  onSelectChat: (peerUsername: string) => void;
  onTogglePin: (peerUsername: string) => void;
}

export const ChatSidebarIsland: React.FC<ChatSidebarIslandProps> = ({
  isDark,
  menu,
  overlay,
  isCovered,
  activeUsername,
  searchQuery,
  selectedPeer,
  visibleChats,
  chatNames,
  pinnedNames,
  isInitialChatsLoaded,
  chatSummaries,
  peerTyping,
  peerRecordingVoice,
  onChangeSearchQuery,
  onSelectChat,
  onTogglePin,
}) => {
  const isSearching = searchQuery.trim().length > 0;
  const [chatMenu, setChatMenu] = useState<(MenuPosition & { username: string }) | null>(null);
  const closeMenu = useCallback(() => setChatMenu(null), []);
  const isMenuChatPinned = chatMenu !== null && pinnedNames.includes(chatMenu.username);
  // Пустое «Избранное» есть у всех: о начале переписки оно не говорит
  const hasNothing = isSearching
    ? visibleChats.length === 0
    : visibleChats.every(({ username }) => username === activeUsername && !chatSummaries[username]);

  const openMenu = (ev: React.MouseEvent, username: string) => {
    ev.preventDefault();
    if (chatNames.includes(username)) setChatMenu({ x: ev.clientX, y: ev.clientY, username });
  };

  return (
    <aside
      className={cn(
        "relative z-20 my-3 ml-3 flex h-[calc(100%-24px)] w-[380px] shrink-0 flex-col overflow-hidden rounded-[24px] border shadow-2xl backdrop-blur-xl",
        isDark
          ? "border-zinc-800/80 bg-[#15151b]/95"
          : "border-zinc-200/90 bg-white/95"
      )}
    >
      <div
        inert={isCovered}
        className="relative z-[5] flex shrink-0 items-center gap-1.5 px-3 pt-3 pb-2.5"
      >
        {menu}
        <div className="relative min-w-0 flex-1">
          <Search className="pointer-events-none absolute top-1/2 left-4 h-[18px] w-[18px] -translate-y-1/2 text-zinc-400" />
          <input
            type="text"
            value={searchQuery}
            onChange={(e) => onChangeSearchQuery(e.target.value)}
            placeholder="Поиск"
            aria-label="Поиск"
            className={cn(
              "h-10 w-full rounded-full border pr-9 pl-11 text-[14.5px] outline-none transition-colors",
              isDark
                ? "border-zinc-800/90 bg-[#202028] text-zinc-100 placeholder:text-zinc-400 focus:border-zinc-700"
                : "border-zinc-200/80 bg-zinc-100 text-zinc-900 placeholder:text-zinc-400 focus:border-zinc-300 focus:bg-white"
            )}
          />
          {searchQuery && (
            <button
              type="button"
              onClick={() => onChangeSearchQuery("")}
              aria-label="Очистить поиск"
              className="absolute top-1/2 right-3.5 -translate-y-1/2 text-zinc-400 hover:text-zinc-200 cursor-pointer"
            >
              <X className="h-4 w-4" />
            </button>
          )}
        </div>
      </div>

      <div
        inert={isCovered}
        className={cn(
          "flex flex-1 flex-col px-3 pb-3",
          hasNothing ? "overflow-hidden" : "overflow-y-auto"
        )}
      >
        {visibleChats.length > 0 && (
          <div className="shrink-0 space-y-0.5 pt-0.5">
            {visibleChats.map((chat) => (
              <ChatListRow
                key={chat.username}
                isDark={isDark}
                chat={chat}
                summary={chatSummaries[chat.username]}
                isSaved={chat.username === activeUsername}
                isPinned={pinnedNames.includes(chat.username)}
                isSelected={chat.username === selectedPeer}
                isTyping={Boolean(peerTyping[chat.username])}
                isRecordingVoice={Boolean(peerRecordingVoice[chat.username])}
                onSelect={() => onSelectChat(chat.username)}
                onContextMenu={(ev) => openMenu(ev, chat.username)}
              />
            ))}
          </div>
        )}

        {hasNothing && isInitialChatsLoaded && (
          <div className="flex min-h-0 flex-1 flex-col items-center justify-center px-6 text-center">
            <motion.div
              initial={{ opacity: 0, scale: 0.96 }}
              animate={{ opacity: 1, scale: 1 }}
              transition={{ type: "spring", stiffness: 320, damping: 28 }}
              className="flex flex-col items-center"
            >
              <div className="relative mb-2 h-44 w-44 overflow-hidden rounded-3xl">
                <img
                  src={emptyChatsMascotUrl}
                  alt="Нет сообщений"
                  draggable={false}
                  className={cn(
                    "h-full w-full object-contain",
                    isDark ? "mix-blend-lighten" : "rounded-3xl"
                  )}
                />
              </div>
              <h3
                className={cn(
                  "text-[15px] font-semibold",
                  isDark ? "text-zinc-200" : "text-zinc-800"
                )}
              >
                {isSearching ? "Ничего не найдено" : "Нет сообщений"}
              </h3>
              <p className="mt-1 text-xs text-zinc-500">
                {isSearching
                  ? "Попробуйте другой запрос"
                  : "Начните переписку первым"}
              </p>
            </motion.div>
          </div>
        )}
      </div>

      {overlay}

      <ContextMenu
        isDark={isDark}
        position={chatMenu}
        items={[
          {
            label: isMenuChatPinned ? "Открепить" : "Закрепить",
            icon: isMenuChatPinned ? PinOff : Pin,
            onSelect: () => chatMenu && onTogglePin(chatMenu.username),
          },
        ]}
        onClose={closeMenu}
      />
    </aside>
  );
};

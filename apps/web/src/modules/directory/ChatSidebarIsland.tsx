import React from "react";
import { motion } from "framer-motion";
import { Check, CheckCheck, LogOut, Search, X } from "lucide-react";
import { type ClientDirectoryPeer } from "../../lib/protoWire";
import { cn } from "../../lib/utils";
import emptyChatsMascotUrl from "../../assets/empty-chats-mascot.webp";
import {
  avatarGradientFor,
  formatShortTime,
  getInitials,
  type PeerChatSummary,
} from "../messaging/chatFormatters";

export interface ChatSidebarIslandProps {
  isDark: boolean;
  activeUsername: string;
  searchQuery: string;
  selectedPeer: string;
  visibleChats: ClientDirectoryPeer[];
  isInitialChatsLoaded: boolean;
  chatSummaries: Record<string, PeerChatSummary>;
  peerTyping: Record<string, number>;
  peerRecordingVoice: Record<string, number>;
  onChangeSearchQuery: (q: string) => void;
  onSelectChat: (peerUsername: string) => void;
  onLogout: () => void;
}

function getChatRowToneClasses(isSelected: boolean, isDark: boolean): string {
  if (isSelected) {
    return "bg-[#2b5278] text-white";
  }
  if (isDark) {
    return "text-zinc-200 hover:bg-zinc-800/45";
  }
  return "text-zinc-800 hover:bg-zinc-100";
}

function getOnlineDotBorderClass(isSelected: boolean, isDark: boolean): string {
  if (isSelected) {
    return "border-[#2b5278]";
  }
  return isDark ? "border-[#15151b]" : "border-white";
}

export const ChatSidebarIsland: React.FC<ChatSidebarIslandProps> = ({
  isDark,
  activeUsername,
  searchQuery,
  selectedPeer,
  visibleChats,
  isInitialChatsLoaded,
  chatSummaries,
  peerTyping,
  peerRecordingVoice,
  onChangeSearchQuery,
  onSelectChat,
  onLogout,
}) => {
  const isSearching = searchQuery.trim().length > 0;

  return (
    <aside
      className={cn(
        "relative z-20 my-3 ml-3 flex h-[calc(100%-24px)] w-[380px] shrink-0 flex-col overflow-hidden rounded-[24px] border shadow-2xl backdrop-blur-xl",
        isDark
          ? "border-zinc-800/80 bg-[#15151b]/95"
          : "border-zinc-200/90 bg-white/95"
      )}
    >
      <div className="flex shrink-0 items-center gap-2 px-3 pt-3 pb-2.5">
        <div className="relative flex-1">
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
        <button
          type="button"
          onClick={onLogout}
          title={`Выйти из @${activeUsername}`}
          aria-label="Выйти из аккаунта"
          className={cn(
            "flex h-10 w-10 shrink-0 items-center justify-center rounded-full border transition-colors cursor-pointer",
            isDark
              ? "border-zinc-800/90 bg-[#202028] text-zinc-400 hover:text-zinc-100"
              : "border-zinc-200/80 bg-zinc-100 text-zinc-500 hover:text-zinc-900"
          )}
        >
          <LogOut className="h-[18px] w-[18px]" />
        </button>
      </div>

      <div
        className={cn(
          "flex-1 px-3 pb-3",
          visibleChats.length === 0 ? "overflow-hidden" : "overflow-y-auto"
        )}
      >
        {visibleChats.length === 0 && isInitialChatsLoaded && (
          <div className="flex h-full flex-col items-center justify-center px-6 text-center">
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

        {visibleChats.length > 0 && (
          <div className="space-y-0.5 pt-0.5">
            {visibleChats.map((peer) => {
              const isSelected = peer.username === selectedPeer;
              const unread = isSelected ? 0 : peer.unread_count;
              const isTyping = Boolean(peerTyping[peer.username]);
              const isRecVoice = Boolean(peerRecordingVoice[peer.username]);
              const summary = chatSummaries[peer.username];

              return (
                <button
                  key={peer.username}
                  type="button"
                  onClick={() => onSelectChat(peer.username)}
                  className={cn(
                    "flex w-full items-center gap-3 rounded-2xl px-3 py-2.5 text-left transition-colors cursor-pointer",
                    getChatRowToneClasses(isSelected, isDark)
                  )}
                >
                  <div
                    className={cn(
                      "relative flex h-[52px] w-[52px] shrink-0 items-center justify-center rounded-full bg-gradient-to-br text-[16px] font-bold text-white shadow-xs",
                      avatarGradientFor(peer.username)
                    )}
                  >
                    {getInitials(peer.display_name || peer.username)}
                    {peer.is_online && (
                      <span
                        className={cn(
                          "absolute right-0 bottom-0 h-3.5 w-3.5 rounded-full border-2 bg-emerald-500",
                          getOnlineDotBorderClass(isSelected, isDark)
                        )}
                      />
                    )}
                  </div>

                  <div className="min-w-0 flex-1">
                    <div className="flex items-center justify-between gap-2">
                      <span className="truncate text-[15.5px] font-semibold">
                        {peer.display_name}
                      </span>

                      <div className="flex shrink-0 items-center gap-1 text-[12px]">
                        {summary?.isMine &&
                          (summary.isReadByPeer ? (
                            <CheckCheck
                              className={cn(
                                "h-4 w-4",
                                isSelected ? "text-sky-200" : "text-sky-400"
                              )}
                            />
                          ) : (
                            <Check
                              className={cn(
                                "h-4 w-4",
                                isSelected ? "text-sky-200" : "text-zinc-500"
                              )}
                            />
                          ))}
                        {summary?.timestampMs ? (
                          <span
                            className={
                              isSelected ? "text-sky-100/80" : "text-zinc-500"
                            }
                          >
                            {formatShortTime(summary.timestampMs)}
                          </span>
                        ) : null}
                      </div>
                    </div>

                    <div className="mt-0.5 flex items-center justify-between gap-2">
                      {isRecVoice && (
                        <span
                          className={cn(
                            "truncate text-[14px] font-medium",
                            isSelected ? "text-sky-200" : "text-sky-400"
                          )}
                        >
                          записывает голосовое...
                        </span>
                      )}
                      {!isRecVoice && isTyping && (
                        <span
                          className={cn(
                            "truncate text-[14px] font-medium",
                            isSelected ? "text-sky-200" : "text-sky-400"
                          )}
                        >
                          печатает...
                        </span>
                      )}
                      {!isRecVoice && !isTyping && (
                        <span
                          className={cn(
                            "truncate text-[14px]",
                            isSelected ? "text-sky-100/85" : "text-zinc-500"
                          )}
                        >
                          {summary?.lastText
                            ? summary.lastText
                            : `@${peer.username}`}
                        </span>
                      )}

                      {unread > 0 && (
                        <span
                          className={cn(
                            "flex h-[22px] min-w-[22px] shrink-0 items-center justify-center rounded-full px-1.5 text-[12px] font-bold",
                            isSelected
                              ? "bg-white text-[#2b5278]"
                              : "bg-sky-500 text-white"
                          )}
                        >
                          {unread > 99 ? "99+" : unread}
                        </span>
                      )}
                    </div>
                  </div>
                </button>
              );
            })}
          </div>
        )}
      </div>
    </aside>
  );
};

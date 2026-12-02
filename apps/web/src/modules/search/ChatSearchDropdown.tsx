import React from "react";
import { AnimatePresence, motion } from "framer-motion";
import { type ClientDecryptedMessageItem } from "../../lib/protoWire";
import { cn } from "../../lib/utils";
import {
  avatarGradientFor,
  formatMessageSummaryLabel,
  formatSearchResultDate,
  getInitials,
  getSearchRowHoverClasses,
  renderHighlightedSnippet,
  type AppliedDateRange,
} from "../messaging/chatFormatters";

export interface ChatSearchDropdownProps {
  isDark: boolean;
  isOpen: boolean;
  chatSearchQuery: string;
  appliedDateRange: AppliedDateRange | null;
  chatSearchResults: ClientDecryptedMessageItem[];
  chatSearchLoading: boolean;
  chatSearchLoadingMore: boolean;
  activeSearchMatchIdx: number;
  resolveSenderDisplayName: (uname: string) => string;
  onScroll: (e: React.UIEvent<HTMLDivElement>) => void;
  onSelectResult: (item: ClientDecryptedMessageItem, idx: number) => void;
}

export const ChatSearchDropdown: React.FC<ChatSearchDropdownProps> = ({
  isDark,
  isOpen,
  chatSearchQuery,
  appliedDateRange,
  chatSearchResults,
  chatSearchLoading,
  chatSearchLoadingMore,
  activeSearchMatchIdx,
  resolveSenderDisplayName,
  onScroll,
  onSelectResult,
}) => {
  const shouldShow =
    isOpen && (chatSearchQuery.trim().length > 0 || Boolean(appliedDateRange));

  return (
    <div className="pointer-events-none w-full max-w-[740px] pl-[66px] pr-[60px]">
      <AnimatePresence>
        {shouldShow && (
          <motion.div
            key="chat-search-dropdown"
            style={{ originY: 0 }}
            initial={{
              opacity: 0,
              y: -8,
              scaleY: 0.9,
              scaleX: 0.985,
              filter: "blur(6px)",
            }}
            animate={{
              opacity: 1,
              y: 0,
              scaleY: 1,
              scaleX: 1,
              filter: "blur(0px)",
            }}
            exit={{
              opacity: 0,
              y: -6,
              scaleY: 0.92,
              scaleX: 0.985,
              filter: "blur(5px)",
            }}
            transition={{
              type: "spring",
              stiffness: 430,
              damping: 29,
              mass: 0.62,
            }}
            onScroll={onScroll}
            className={cn(
              "pointer-events-auto mt-1 max-h-[340px] w-full overflow-y-auto rounded-[16px] border p-1.5 shadow-2xl backdrop-blur-2xl",
              isDark
                ? "border-zinc-800/90 bg-[#181820]/96 text-zinc-100"
                : "border-zinc-200/90 bg-white/96 text-zinc-900"
            )}
          >
            {chatSearchResults.length === 0 ? (
              <motion.div
                initial={{ opacity: 0 }}
                animate={{ opacity: 1 }}
                className="py-6 text-center text-[13.5px] text-zinc-400"
              >
                {chatSearchLoading
                  ? "Поиск по истории..."
                  : "Совпадений не найдено"}
              </motion.div>
            ) : (
              <div className="space-y-0.5">
                {chatSearchResults.map((item, idx) => {
                  const senderLabel = resolveSenderDisplayName(
                    item.sender_username
                  );
                  const isActiveMatch = idx === activeSearchMatchIdx;
                  return (
                    <motion.button
                      key={`sr-${item.message_id_short}-${item.ratchet_step}-${idx}`}
                      type="button"
                      initial={{ opacity: 0, y: 4 }}
                      animate={{ opacity: 1, y: 0 }}
                      transition={{
                        duration: 0.15,
                        delay: Math.min(idx, 7) * 0.016,
                      }}
                      onClick={() => onSelectResult(item, idx)}
                      className={cn(
                        "relative flex w-full items-center gap-3 rounded-[14px] px-3 py-2 text-left transition-colors cursor-pointer",
                        getSearchRowHoverClasses(isActiveMatch, isDark)
                      )}
                    >
                      {isActiveMatch && (
                        <motion.span
                          layoutId="search-dropdown-active-row"
                          transition={{
                            type: "spring",
                            stiffness: 460,
                            damping: 32,
                          }}
                          className={cn(
                            "pointer-events-none absolute inset-0 rounded-[14px]",
                            isDark ? "bg-white/[0.09]" : "bg-sky-50"
                          )}
                        />
                      )}
                      <div
                        className={cn(
                          "relative z-10 flex h-10 w-10 shrink-0 items-center justify-center rounded-full bg-gradient-to-br text-sm font-bold text-white shadow-xs",
                          avatarGradientFor(item.sender_username)
                        )}
                      >
                        {getInitials(senderLabel)}
                      </div>
                      <div className="relative z-10 min-w-0 flex-1">
                        <div className="flex items-center justify-between gap-2">
                          <span className="truncate text-[14.5px] font-semibold">
                            {senderLabel}
                          </span>
                          <span className="shrink-0 text-[12px] text-zinc-400">
                            {formatSearchResultDate(item.timestamp_ms)}
                          </span>
                        </div>
                        <p
                          className={cn(
                            "mt-0.5 truncate text-[13.5px]",
                            isDark ? "text-zinc-300" : "text-zinc-600"
                          )}
                        >
                          {item.reply_to_text ? (
                            <span className="mr-1 text-zinc-400">↪</span>
                          ) : null}
                          {renderHighlightedSnippet(
                            formatMessageSummaryLabel(item),
                            chatSearchQuery
                          )}
                        </p>
                      </div>
                    </motion.button>
                  );
                })}
                {chatSearchLoadingMore && (
                  <div className="py-2 text-center text-[12px] text-zinc-400">
                    Подгрузка следующих сообщений...
                  </div>
                )}
              </div>
            )}
          </motion.div>
        )}
      </AnimatePresence>
    </div>
  );
};

import React from "react";
import { AnimatePresence, motion } from "framer-motion";
import { Calendar, ChevronDown, ChevronUp, Search, X } from "lucide-react";
import { cn } from "../../lib/utils";
import type { AppliedDateRange } from "../messaging/chatFormatters";

export interface ChatSearchBarProps {
  isDark: boolean;
  chatSearchQuery: string;
  appliedDateRange: AppliedDateRange | null;
  hasResults: boolean;
  calendarOpen: boolean;
  chatSearchInputRef: React.RefObject<HTMLInputElement | null>;
  ref?: React.Ref<HTMLDivElement>;
  onCloseChatSearch: () => void;
  onChangeSearchQuery: (q: string) => void;
  onFocusSearchInput: () => void;
  onClearAppliedDateRange: () => void;
  onClearSearchInputs: () => void;
  onStepSearchMatch: (dir: "older" | "newer") => void;
  onToggleCalendar: () => void;
}

function getCalendarBtnClasses(
  isActive: boolean,
  isDark: boolean
): string {
  if (isActive) {
    return "bg-sky-500/20 text-sky-400";
  }
  if (isDark) {
    return "text-zinc-300 hover:bg-white/[0.06] hover:text-white";
  }
  return "text-zinc-600 hover:bg-zinc-100 hover:text-zinc-900";
}

/** Строка поиска по сообщениям внутри шапки чата. */
export const ChatSearchBar: React.FC<ChatSearchBarProps> = ({
  isDark,
  chatSearchQuery,
  appliedDateRange,
  hasResults,
  calendarOpen,
  chatSearchInputRef,
  ref,
  onCloseChatSearch,
  onChangeSearchQuery,
  onFocusSearchInput,
  onClearAppliedDateRange,
  onClearSearchInputs,
  onStepSearchMatch,
  onToggleCalendar,
}) => (
  <motion.div
    ref={ref}
    initial={{ opacity: 0 }}
    animate={{ opacity: 1 }}
    exit={{ opacity: 0 }}
    transition={{ duration: 0.16 }}
    className="flex min-w-0 flex-1 items-center gap-2.5"
  >
    <motion.div
      style={{ originX: 1 }}
      initial={{ opacity: 0, scaleX: 0.42, filter: "blur(5px)" }}
      animate={{ opacity: 1, scaleX: 1, filter: "blur(0px)" }}
      exit={{ opacity: 0, scaleX: 0.52, filter: "blur(4px)" }}
      transition={{
        type: "spring",
        stiffness: 420,
        damping: 30,
        mass: 0.62,
      }}
      className={cn(
        "flex h-10 min-w-0 flex-1 items-center gap-2 rounded-full border px-3.5 transition-colors",
        isDark
          ? "border-zinc-800/80 bg-[#23232d] focus-within:border-zinc-700"
          : "border-zinc-200 bg-zinc-100 focus-within:border-zinc-300 focus-within:bg-white"
      )}
    >
      <Search className="h-[18px] w-[18px] shrink-0 text-zinc-400" />

      <AnimatePresence initial={false}>
        {appliedDateRange && (
          <motion.span
            key="applied-date-chip"
            initial={{ opacity: 0, scale: 0.72, x: -6 }}
            animate={{ opacity: 1, scale: 1, x: 0 }}
            exit={{ opacity: 0, scale: 0.72, x: -6 }}
            transition={{
              type: "spring",
              stiffness: 460,
              damping: 28,
            }}
            className="inline-flex shrink-0 items-center gap-1 rounded-full bg-sky-500/20 px-2.5 py-0.5 text-[12px] font-medium text-sky-400"
          >
            {appliedDateRange.label}
            <button
              type="button"
              onClick={onClearAppliedDateRange}
              aria-label="Убрать дату"
              className="hover:text-sky-200 cursor-pointer"
            >
              <X className="h-3 w-3" />
            </button>
          </motion.span>
        )}
      </AnimatePresence>

      <input
        ref={chatSearchInputRef}
        type="text"
        value={chatSearchQuery}
        onFocus={onFocusSearchInput}
        onChange={(e) => onChangeSearchQuery(e.target.value)}
        onKeyDown={(e) => {
          if (e.key === "Enter" && hasResults) {
            e.preventDefault();
            onStepSearchMatch(e.shiftKey ? "newer" : "older");
          }
        }}
        placeholder="Поиск"
        aria-label="Поиск по сообщениям"
        className={cn(
          "h-full min-w-0 flex-1 bg-transparent text-[14.5px] outline-none",
          isDark
            ? "text-zinc-100 placeholder:text-zinc-500"
            : "text-zinc-900 placeholder:text-zinc-400"
        )}
      />

      <AnimatePresence initial={false}>
        {(chatSearchQuery || appliedDateRange) && (
          <motion.div
            key="search-match-nav"
            initial={{ opacity: 0, scale: 0.82, x: 6 }}
            animate={{ opacity: 1, scale: 1, x: 0 }}
            exit={{ opacity: 0, scale: 0.82, x: 6 }}
            transition={{
              type: "spring",
              stiffness: 440,
              damping: 28,
            }}
            className="flex shrink-0 items-center gap-0.5"
          >
            <motion.button
              type="button"
              whileTap={{ scale: 0.86 }}
              onClick={() => onStepSearchMatch("older")}
              disabled={!hasResults}
              aria-label="Предыдущее совпадение"
              className="flex h-7 w-7 items-center justify-center rounded-full text-zinc-400 transition-colors hover:bg-white/[0.08] hover:text-zinc-100 disabled:opacity-35 cursor-pointer"
            >
              <ChevronUp className="h-4 w-4" />
            </motion.button>
            <motion.button
              type="button"
              whileTap={{ scale: 0.86 }}
              onClick={() => onStepSearchMatch("newer")}
              disabled={!hasResults}
              aria-label="Следующее совпадение"
              className="flex h-7 w-7 items-center justify-center rounded-full text-zinc-400 transition-colors hover:bg-white/[0.08] hover:text-zinc-100 disabled:opacity-35 cursor-pointer"
            >
              <ChevronDown className="h-4 w-4" />
            </motion.button>
          </motion.div>
        )}
      </AnimatePresence>

      <motion.button
        type="button"
        whileHover={{ scale: 1.08 }}
        whileTap={{ scale: 0.88 }}
        onClick={() => {
          if (chatSearchQuery || appliedDateRange) {
            onClearSearchInputs();
          } else {
            onCloseChatSearch();
          }
        }}
        aria-label="Очистить или закрыть поиск"
        className="flex h-7 w-7 shrink-0 items-center justify-center rounded-full text-zinc-400 transition-colors hover:bg-white/[0.08] hover:text-zinc-100 cursor-pointer"
      >
        <X className="h-4 w-4" />
      </motion.button>
    </motion.div>

    <motion.button
      type="button"
      initial={{ opacity: 0, scale: 0.5, rotate: -16 }}
      animate={{ opacity: 1, scale: 1, rotate: 0 }}
      exit={{ opacity: 0, scale: 0.5, rotate: 14 }}
      whileHover={{ scale: 1.08 }}
      whileTap={{ scale: 0.9 }}
      transition={{
        type: "spring",
        stiffness: 450,
        damping: 26,
        mass: 0.55,
      }}
      onClick={onToggleCalendar}
      aria-label="Поиск по дате или периоду"
      className={cn(
        "flex h-9 w-9 shrink-0 items-center justify-center rounded-full transition-colors cursor-pointer",
        getCalendarBtnClasses(
          calendarOpen || Boolean(appliedDateRange),
          isDark
        )
      )}
    >
      <Calendar className="h-5 w-5" />
    </motion.button>
  </motion.div>
);

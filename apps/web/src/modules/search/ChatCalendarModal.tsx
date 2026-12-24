import React from "react";
import { createPortal } from "react-dom";
import { AnimatePresence, motion } from "framer-motion";
import { ChevronDown, ChevronUp, X } from "lucide-react";
import { cn } from "../../lib/utils";
import {
  buildCalendarDays,
  getCalendarDayCellClasses,
  isSameCalendarDay,
  MONTH_NAMES_RU,
} from "../messaging/chatFormatters";

export interface ChatCalendarModalProps {
  isDark: boolean;
  calendarOpen: boolean;
  calendarSlideDir: 1 | -1;
  calendarViewDate: Date;
  calendarMode: "day" | "period";
  calStartDate: Date | null;
  calEndDate: Date | null;
  onClose: () => void;
  onStepMonth: (dir: -1 | 1) => void;
  onChangeMode: (mode: "day" | "period") => void;
  onDayClick: (day: Date) => void;
  onApply: () => void;
}

export const ChatCalendarModal: React.FC<ChatCalendarModalProps> = ({
  isDark,
  calendarOpen,
  calendarSlideDir,
  calendarViewDate,
  calendarMode,
  calStartDate,
  calEndDate,
  onClose,
  onStepMonth,
  onChangeMode,
  onDayClick,
  onApply,
}) =>
  // Внутри чата окно оказалось бы под списком чатов
  createPortal(
    <AnimatePresence>
      {calendarOpen && (
        <motion.div
          key="calendar-modal-backdrop"
          initial={{ opacity: 0 }}
          animate={{ opacity: 1 }}
          exit={{ opacity: 0 }}
          transition={{ duration: 0.16 }}
          onClick={onClose}
          className="fixed inset-0 z-50 flex items-center justify-center bg-black/55 px-4 backdrop-blur-xs"
        >
          <motion.div
            initial={{ opacity: 0, scale: 0.92, y: 10 }}
            animate={{ opacity: 1, scale: 1, y: 0 }}
            exit={{ opacity: 0, scale: 0.94, y: 10 }}
            transition={{
              type: "spring",
              stiffness: 440,
              damping: 30,
              mass: 0.6,
            }}
            onClick={(ev) => ev.stopPropagation()}
            className={cn(
              "w-full max-w-[340px] overflow-hidden rounded-[22px] border p-4 shadow-2xl",
              isDark
                ? "border-zinc-800/90 bg-[#1e1e26] text-zinc-100"
                : "border-zinc-200 bg-white text-zinc-900"
            )}
          >
            <div className="flex items-center justify-between">
              <div className="flex items-center gap-2.5 overflow-hidden">
                <motion.button
                  type="button"
                  whileHover={{ scale: 1.08 }}
                  whileTap={{ scale: 0.88 }}
                  onClick={onClose}
                  aria-label="Закрыть календарь"
                  className="flex h-8 w-8 shrink-0 items-center justify-center rounded-full text-zinc-400 transition-colors hover:bg-white/[0.08] hover:text-zinc-100 cursor-pointer"
                >
                  <X className="h-4 w-4" />
                </motion.button>
                <AnimatePresence mode="popLayout" initial={false}>
                  <motion.span
                    key={`cal-title-${calendarViewDate.getFullYear()}-${calendarViewDate.getMonth()}`}
                    initial={{
                      opacity: 0,
                      y: calendarSlideDir * 10,
                    }}
                    animate={{ opacity: 1, y: 0 }}
                    exit={{
                      opacity: 0,
                      y: calendarSlideDir * -10,
                    }}
                    transition={{
                      type: "spring",
                      stiffness: 460,
                      damping: 32,
                    }}
                    className="text-[16px] font-semibold"
                  >
                    {MONTH_NAMES_RU[calendarViewDate.getMonth()]}{" "}
                    {calendarViewDate.getFullYear()}
                  </motion.span>
                </AnimatePresence>
              </div>

              <div className="flex items-center gap-1">
                <motion.button
                  type="button"
                  whileHover={{ scale: 1.08 }}
                  whileTap={{ scale: 0.86 }}
                  aria-label="Предыдущий месяц"
                  onClick={() => onStepMonth(-1)}
                  className="flex h-8 w-8 items-center justify-center rounded-full text-sky-400 transition-colors hover:bg-white/[0.08] cursor-pointer"
                >
                  <ChevronUp className="h-4 w-4" />
                </motion.button>
                <motion.button
                  type="button"
                  whileHover={{ scale: 1.08 }}
                  whileTap={{ scale: 0.86 }}
                  aria-label="Следующий месяц"
                  onClick={() => onStepMonth(1)}
                  className="flex h-8 w-8 items-center justify-center rounded-full text-sky-400 transition-colors hover:bg-white/[0.08] cursor-pointer"
                >
                  <ChevronDown className="h-4 w-4" />
                </motion.button>
              </div>
            </div>

            <div
              className={cn(
                "mt-3 grid grid-cols-2 rounded-xl p-1 text-[12.5px] font-medium",
                isDark ? "bg-zinc-900/80" : "bg-zinc-100"
              )}
            >
              <button
                type="button"
                onClick={() => onChangeMode("day")}
                className={cn(
                  "relative rounded-lg py-1.5 transition-colors cursor-pointer",
                  calendarMode === "day"
                    ? "text-white"
                    : "text-zinc-400 hover:text-zinc-200"
                )}
              >
                {calendarMode === "day" && (
                  <motion.span
                    layoutId="calendar-mode-active-pill"
                    transition={{
                      type: "spring",
                      stiffness: 480,
                      damping: 32,
                    }}
                    className="pointer-events-none absolute inset-0 rounded-lg bg-sky-500 shadow-xs"
                  />
                )}
                <span className="relative z-10">День</span>
              </button>
              <button
                type="button"
                onClick={() => onChangeMode("period")}
                className={cn(
                  "relative rounded-lg py-1.5 transition-colors cursor-pointer",
                  calendarMode === "period"
                    ? "text-white"
                    : "text-zinc-400 hover:text-zinc-200"
                )}
              >
                {calendarMode === "period" && (
                  <motion.span
                    layoutId="calendar-mode-active-pill"
                    transition={{
                      type: "spring",
                      stiffness: 480,
                      damping: 32,
                    }}
                    className="pointer-events-none absolute inset-0 rounded-lg bg-sky-500 shadow-xs"
                  />
                )}
                <span className="relative z-10">Период</span>
              </button>
            </div>

            <div className="mt-3 grid grid-cols-7 text-center text-[12px] font-medium">
              {["Пн", "Вт", "Ср", "Чт", "Пт", "Сб", "Вс"].map((wd, idx) => (
                <div
                  key={wd}
                  className={cn(
                    "py-1",
                    idx >= 5 ? "text-rose-400" : "text-zinc-400"
                  )}
                >
                  {wd}
                </div>
              ))}
            </div>

            <div className="mt-1 overflow-hidden">
              <AnimatePresence mode="popLayout" initial={false}>
                <motion.div
                  key={`cal-grid-${calendarViewDate.getFullYear()}-${calendarViewDate.getMonth()}`}
                  initial={{
                    opacity: 0,
                    y: calendarSlideDir * 16,
                  }}
                  animate={{ opacity: 1, y: 0 }}
                  exit={{
                    opacity: 0,
                    y: calendarSlideDir * -16,
                  }}
                  transition={{
                    type: "spring",
                    stiffness: 430,
                    damping: 32,
                    mass: 0.6,
                  }}
                  className="grid grid-cols-7 gap-y-1 text-center text-[13.5px]"
                >
                  {buildCalendarDays(
                    calendarViewDate.getFullYear(),
                    calendarViewDate.getMonth()
                  ).map((day, idx) => {
                    if (!day) {
                      return <div key={`empty-${idx}`} />;
                    }
                    const dayMs = day.getTime();
                    const todayMs = Date.now();
                    const isFuture =
                      dayMs > todayMs && !isSameCalendarDay(dayMs, todayMs);
                    const isStart =
                      calStartDate !== null &&
                      isSameCalendarDay(dayMs, calStartDate.getTime());
                    const isEnd =
                      calEndDate !== null &&
                      isSameCalendarDay(dayMs, calEndDate.getTime());
                    const inRange =
                      calStartDate !== null &&
                      calEndDate !== null &&
                      dayMs > calStartDate.getTime() &&
                      dayMs < calEndDate.getTime();
                    const isWeekend = day.getDay() === 0 || day.getDay() === 6;

                    return (
                      <motion.button
                        key={day.toISOString()}
                        type="button"
                        disabled={isFuture}
                        whileTap={isFuture ? undefined : { scale: 0.88 }}
                        onClick={() => onDayClick(day)}
                        className={cn(
                          "mx-auto flex h-9 w-9 items-center justify-center rounded-full font-medium transition-colors cursor-pointer disabled:opacity-30 disabled:cursor-default",
                          getCalendarDayCellClasses(
                            isStart || isEnd,
                            inRange,
                            isWeekend,
                            isDark
                          )
                        )}
                      >
                        {day.getDate()}
                      </motion.button>
                    );
                  })}
                </motion.div>
              </AnimatePresence>
            </div>

            <motion.button
              type="button"
              disabled={!calStartDate}
              whileHover={calStartDate ? { scale: 1.012 } : undefined}
              whileTap={calStartDate ? { scale: 0.975 } : undefined}
              onClick={onApply}
              className="mt-4 w-full rounded-xl bg-sky-500 py-2.5 text-[14px] font-semibold text-white shadow-md transition-colors hover:bg-sky-400 disabled:opacity-45 cursor-pointer"
            >
              {calendarMode === "period"
                ? "Показать за период"
                : "Перейти к дате"}
            </motion.button>
          </motion.div>
        </motion.div>
      )}
    </AnimatePresence>,
    document.body
  );

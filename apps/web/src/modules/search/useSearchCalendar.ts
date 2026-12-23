import { useCallback, useState } from "react";
import { isSameCalendarDay, type AppliedDateRange } from "../messaging/chatFormatters";

export interface CalendarSelection {
  range: AppliedDateRange;
  isSingleDay: boolean;
}

function dayBounds(from: Date, to: Date): { fromMs: number; toMs: number } {
  return {
    fromMs: new Date(from.getFullYear(), from.getMonth(), from.getDate()).getTime(),
    toMs: new Date(to.getFullYear(), to.getMonth(), to.getDate(), 23, 59, 59, 999).getTime(),
  };
}

function rangeLabel(from: Date, to: Date): string {
  const format = (day: Date) =>
    day.toLocaleDateString("ru-RU", { day: "numeric", month: "short" });
  return isSameCalendarDay(from.getTime(), to.getTime())
    ? format(from)
    : `${format(from)} – ${format(to)}`;
}

/** Состояние календаря в поиске по чату. */
export function useSearchCalendar(onApply: (selection: CalendarSelection) => void) {
  const [isOpen, setIsOpen] = useState(false);
  const [slideDir, setSlideDir] = useState<1 | -1>(1);
  const [viewDate, setViewDate] = useState(() => new Date());
  const [mode, setMode] = useState<"day" | "period">("day");
  const [startDate, setStartDate] = useState<Date | null>(() => new Date());
  const [endDate, setEndDate] = useState<Date | null>(null);
  const [appliedDateRange, setAppliedDateRange] = useState<AppliedDateRange | null>(null);

  const closeAndClearDates = useCallback(() => {
    setIsOpen(false);
    setAppliedDateRange(null);
  }, []);

  const stepMonth = (dir: 1 | -1) => {
    setSlideDir(dir);
    setViewDate((d) => new Date(d.getFullYear(), d.getMonth() + dir, 1));
  };

  const changeMode = (next: "day" | "period") => {
    setMode(next);
    if (next === "day") setEndDate(null);
  };

  const pickDay = (day: Date) => {
    const startsAnew = mode === "day" || !startDate || endDate !== null;
    if (startsAnew) {
      setStartDate(day);
      setEndDate(null);
    } else if (day < startDate) {
      setEndDate(startDate);
      setStartDate(day);
    } else {
      setEndDate(day);
    }
  };

  const apply = () => {
    if (!startDate) return;
    const last = endDate ?? startDate;
    const range = { ...dayBounds(startDate, last), label: rangeLabel(startDate, last) };
    setIsOpen(false);
    setAppliedDateRange(range);
    onApply({ range, isSingleDay: mode === "day" });
  };

  return {
    isOpen,
    setIsOpen,
    slideDir,
    viewDate,
    mode,
    startDate,
    endDate,
    appliedDateRange,
    setAppliedDateRange,
    closeAndClearDates,
    stepMonth,
    changeMode,
    pickDay,
    apply,
  };
}

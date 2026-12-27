import React from "react";
import { AnimatePresence, motion } from "framer-motion";
import { Forward, Pencil, Reply, X } from "lucide-react";
import { cn } from "../../lib/utils";

const ICONS = { edit: Pencil, reply: Reply, forward: Forward };

const BANNER_HEIGHT_SPRING = {
  type: "spring" as const,
  stiffness: 390,
  damping: 34,
  mass: 0.68,
};

/** Что произойдёт с сообщением над полем ввода. */
export interface ComposeAction {
  kind: keyof typeof ICONS;
  title: string;
  text: string;
}

export interface ComposeBannerProps {
  isDark: boolean;
  action: ComposeAction | null;
  onCancel: () => void;
}

/** Плашка раскрывает height и marginBottom плавно, поэтому поле ввода не прыгает. */
export const ComposeBanner: React.FC<ComposeBannerProps> = ({ isDark, action, onCancel }) => {
  const Icon = ICONS[action?.kind ?? "reply"];
  const isEdit = action?.kind === "edit";
  return (
    <AnimatePresence initial={false}>
      {action && (
        <motion.div
          key="compose-action-banner-slot"
          initial={{ height: 0, marginBottom: 0, opacity: 0 }}
          animate={{ height: 50, marginBottom: 8, opacity: 1 }}
          exit={{ height: 0, marginBottom: 0, opacity: 0 }}
          transition={{
            height: BANNER_HEIGHT_SPRING,
            marginBottom: BANNER_HEIGHT_SPRING,
            opacity: { duration: 0.16, ease: "easeOut" },
          }}
          className="pointer-events-none flex w-full items-end overflow-visible"
        >
          <motion.div
            initial={{ y: 8, scale: 0.97 }}
            animate={{ y: 0, scale: 1 }}
            exit={{ y: 8, scale: 0.97 }}
            transition={BANNER_HEIGHT_SPRING}
            className={cn(
              "pointer-events-auto flex h-[50px] w-full items-center justify-between gap-3 rounded-2xl border px-4 py-2 shadow-lg backdrop-blur-xl",
              isDark
                ? "border-zinc-800/90 bg-[#17171f]/95 text-zinc-100"
                : "border-zinc-200/90 bg-white/95 text-zinc-900",
            )}
          >
            <div className="flex min-w-0 flex-1 items-center gap-2.5">
              <Icon className={cn("h-4 w-4 shrink-0", isEdit ? "text-amber-400" : "text-sky-400")} />
              <div
                className={cn(
                  "h-7 w-0.5 shrink-0 rounded-full",
                  isEdit ? "bg-amber-400" : "bg-sky-400",
                )}
              />
              <div className="flex min-w-0 flex-1 flex-col">
                <span
                  className={cn(
                    "truncate text-[11.5px] font-semibold leading-tight",
                    isEdit ? "text-amber-400" : "text-sky-400",
                  )}
                >
                  {action.title}
                </span>
                <span className="truncate text-xs text-zinc-400">{action.text}</span>
              </div>
            </div>

            <button
              type="button"
              aria-label="Отменить действие"
              onClick={onCancel}
              className="rounded-full p-1 text-zinc-400 hover:bg-zinc-800/50 hover:text-zinc-200 cursor-pointer"
            >
              <X className="h-4 w-4" />
            </button>
          </motion.div>
        </motion.div>
      )}
    </AnimatePresence>
  );
};

import React from "react";
import { AnimatePresence, motion } from "framer-motion";
import { Check } from "lucide-react";
import { cn } from "../../lib/utils";

export interface DeleteMessageModalProps {
  isDark: boolean;
  isOpen: boolean;
  /** В «Избранном» собеседника нет, спрашивать о нём незачем. */
  hasPeer: boolean;
  forEveryone: boolean;
  onChangeForEveryone: (checked: boolean) => void;
  onCancel: () => void;
  onConfirm: () => void;
}

const PANEL_SPRING = { type: "spring" as const, stiffness: 460, damping: 32, mass: 0.7 };

/** Выглядит так же, как окно отправки файла. */
export const DeleteMessageModal: React.FC<DeleteMessageModalProps> = ({
  isDark,
  isOpen,
  hasPeer,
  forEveryone,
  onChangeForEveryone,
  onCancel,
  onConfirm,
}) => (
  <AnimatePresence>
    {isOpen && (
      <motion.div
        key="delete-message"
        initial={{ opacity: 0 }}
        animate={{ opacity: 1 }}
        exit={{ opacity: 0 }}
        transition={{ duration: 0.16 }}
        className="fixed inset-0 z-50 flex items-center justify-center p-4"
      >
        <button
          type="button"
          aria-label="Закрыть окно удаления"
          onClick={onCancel}
          className="absolute inset-0 cursor-default bg-black/60 backdrop-blur-sm"
        />
        <motion.div
          role="dialog"
          aria-modal="true"
          aria-labelledby="delete-message-title"
          initial={{ opacity: 0, scale: 0.92, y: 14 }}
          animate={{ opacity: 1, scale: 1, y: 0 }}
          exit={{ opacity: 0, scale: 0.94, y: 10 }}
          transition={PANEL_SPRING}
          className={cn(
            "relative z-10 w-[340px] max-w-full rounded-[22px] border p-5 shadow-2xl",
            isDark
              ? "border-zinc-800/90 bg-[#17171f] text-zinc-100"
              : "border-zinc-200 bg-white text-zinc-900",
          )}
        >
          <h3 id="delete-message-title" className="text-[17px] leading-6 font-semibold">
            Удалить сообщение?
          </h3>

          {hasPeer && (
            <label
              className={cn(
                "mt-4 flex items-center gap-3 text-[15px] leading-5 select-none cursor-pointer",
                isDark ? "text-zinc-300" : "text-zinc-700",
              )}
            >
              <span className="relative flex h-5 w-5 shrink-0">
                <input
                  type="checkbox"
                  checked={forEveryone}
                  onChange={(ev) => onChangeForEveryone(ev.target.checked)}
                  className={cn(
                    "peer h-5 w-5 appearance-none rounded-[6px] border-2 outline-none transition-colors cursor-pointer checked:border-sky-500 checked:bg-sky-500 focus-visible:ring-2 focus-visible:ring-sky-500/50",
                    isDark ? "border-zinc-600" : "border-zinc-400",
                  )}
                />
                <Check className="pointer-events-none absolute inset-0 m-auto h-3.5 w-3.5 stroke-[3.5] text-white opacity-0 transition-opacity peer-checked:opacity-100" />
              </span>
              Удалить и у собеседника
            </label>
          )}

          <div className="mt-5 grid grid-cols-2 gap-2.5">
            <button
              type="button"
              onClick={onCancel}
              className={cn(
                "h-10 rounded-full text-[14px] font-semibold transition-colors cursor-pointer",
                isDark ? "bg-white/[0.07] hover:bg-white/[0.12]" : "bg-zinc-100 hover:bg-zinc-200/80",
              )}
            >
              Отмена
            </button>
            <button
              type="button"
              onClick={onConfirm}
              className="h-10 rounded-full bg-rose-500 text-[14px] font-semibold text-white shadow-md transition-colors hover:bg-rose-400 active:scale-[0.97] cursor-pointer"
            >
              Удалить
            </button>
          </div>
        </motion.div>
      </motion.div>
    )}
  </AnimatePresence>
);

import React from "react";
import { createPortal } from "react-dom";
import { AnimatePresence, motion } from "framer-motion";
import { cn } from "../../lib/utils";

export interface ConfirmDialogProps {
  isDark: boolean;
  isOpen: boolean;
  title: string;
  confirmLabel: string;
  onCancel: () => void;
  onConfirm: () => void;
  isBusy?: boolean;
  children?: React.ReactNode;
}

const PANEL_SPRING = { type: "spring" as const, stiffness: 460, damping: 32, mass: 0.7 };

/** Окно с вопросом о том, чего не вернуть. Выглядит так же, как окно отправки файла. */
export const ConfirmDialog: React.FC<ConfirmDialogProps> = ({
  isDark,
  isOpen,
  title,
  confirmLabel,
  onCancel,
  onConfirm,
  isBusy = false,
  children,
}) =>
  // Внутри острова окно обрезалось бы его краем
  createPortal(
    <AnimatePresence>
      {isOpen && (
        <motion.div
          key="confirm"
          initial={{ opacity: 0 }}
          animate={{ opacity: 1 }}
          exit={{ opacity: 0 }}
          transition={{ duration: 0.16 }}
          className="fixed inset-0 z-50 flex items-center justify-center p-4"
        >
          <button
            type="button"
            aria-label="Закрыть окно"
            onClick={onCancel}
            className="absolute inset-0 cursor-default bg-black/60 backdrop-blur-sm"
          />
          <motion.div
            role="dialog"
            aria-modal="true"
            aria-label={title}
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
            <h3 className="text-[17px] leading-6 font-semibold">{title}</h3>
            {children}
            <div className="mt-5 grid grid-cols-2 gap-2.5">
              <button
                type="button"
                onClick={onCancel}
                className={cn(
                  "h-10 rounded-full text-[14px] font-semibold transition-colors cursor-pointer",
                  isDark
                    ? "bg-white/[0.07] hover:bg-white/[0.12]"
                    : "bg-zinc-100 hover:bg-zinc-200/80",
                )}
              >
                Отмена
              </button>
              <button
                type="button"
                disabled={isBusy}
                onClick={onConfirm}
                className="h-10 rounded-full bg-rose-500 text-[14px] font-semibold text-white shadow-md transition-colors hover:bg-rose-400 active:scale-[0.97] cursor-pointer disabled:opacity-60"
              >
                {confirmLabel}
              </button>
            </div>
          </motion.div>
        </motion.div>
      )}
    </AnimatePresence>,
    document.body,
  );

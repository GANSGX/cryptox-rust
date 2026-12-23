import React, { useEffect, useRef } from "react";
import { AnimatePresence, motion } from "framer-motion";
import { ShieldCheck } from "lucide-react";
import { cn } from "../../lib/utils";
import type { ChatSecurity } from "./useChatSecurity";

export interface SafetyCodeModalProps {
  isDark: boolean;
  peerDisplayName: string;
  security: ChatSecurity;
}

/** Код безопасности: если у обоих он одинаковый, переписку никто не перехватывает. */
export const SafetyCodeModal: React.FC<SafetyCodeModalProps> = ({
  isDark,
  peerDisplayName,
  security,
}) => {
  const closeRef = useRef<HTMLButtonElement | null>(null);

  useEffect(() => {
    if (security.isOpen) closeRef.current?.focus();
  }, [security.isOpen]);

  return (
    <AnimatePresence>
      {security.isOpen && (
        <motion.div
          key="safety-code-backdrop"
          initial={{ opacity: 0 }}
          animate={{ opacity: 1 }}
          exit={{ opacity: 0 }}
          transition={{ duration: 0.15 }}
          onClick={security.close}
          className="fixed inset-0 z-50 flex items-center justify-center bg-black/55 px-4 backdrop-blur-xs"
        >
          <motion.div
            role="dialog"
            aria-modal="true"
            aria-labelledby="safety-code-title"
            initial={{ opacity: 0, scale: 0.94, y: 8 }}
            animate={{ opacity: 1, scale: 1, y: 0 }}
            exit={{ opacity: 0, scale: 0.96, y: 8 }}
            transition={{ type: "spring", stiffness: 440, damping: 30, mass: 0.6 }}
            onClick={(ev) => ev.stopPropagation()}
            className={cn(
              "w-full max-w-[380px] rounded-2xl border p-5 shadow-2xl",
              isDark
                ? "border-zinc-800/90 bg-[#181820] text-zinc-100"
                : "border-zinc-200 bg-white text-zinc-900",
            )}
          >
            <h3 id="safety-code-title" className="flex items-center gap-2 text-[16px] font-semibold">
              <ShieldCheck className="h-5 w-5 text-emerald-400" />
              Код безопасности
            </h3>
            <p
              className={cn(
                "mt-2 text-[13.5px] leading-relaxed",
                isDark ? "text-zinc-300" : "text-zinc-600",
              )}
            >
              Сообщения и файлы читаете только вы и {peerDisplayName}. Чтобы убедиться,
              сравните эти цифры лично или по телефону: у вас обоих они должны совпасть.
            </p>
            <p
              className={cn(
                "mt-4 grid grid-cols-4 gap-x-3 gap-y-2 rounded-xl p-4 text-center font-mono text-[15px] font-semibold tracking-wider select-text",
                isDark ? "bg-black/30" : "bg-zinc-100",
              )}
            >
              {security.safetyCode.split(" ").map((group, idx) => (
                <span key={`${idx}-${group}`}>{group}</span>
              ))}
            </p>
            <label className="mt-4 flex items-center gap-3 select-none cursor-pointer">
              <input
                type="checkbox"
                checked={security.isVerified}
                onChange={(e) => security.setVerified(e.target.checked)}
                className="h-4 w-4 accent-emerald-500 cursor-pointer"
              />
              <span className="text-[13.5px]">Мы сверили код, он совпал</span>
            </label>
            <div className="mt-5 flex justify-end">
              <button
                ref={closeRef}
                type="button"
                onClick={security.close}
                className={cn(
                  "rounded-xl px-4 py-2 text-[13.5px] font-medium transition-colors cursor-pointer",
                  isDark ? "text-sky-400 hover:bg-sky-500/10" : "text-sky-600 hover:bg-sky-50",
                )}
              >
                Готово
              </button>
            </div>
          </motion.div>
        </motion.div>
      )}
    </AnimatePresence>
  );
};

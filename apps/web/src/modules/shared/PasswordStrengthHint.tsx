import React from "react";
import { AnimatePresence, motion } from "framer-motion";
import { AlertCircle, CheckCircle2 } from "lucide-react";
import { cn } from "../../lib/utils";
import type { PasswordEvaluation } from "./passwordPolicy";

function getPasswordHintBannerClasses(
  ruleNoBadDigits: boolean,
  isPasswordFullyValid: boolean,
  isDark: boolean,
): string {
  if (!ruleNoBadDigits) {
    return isDark
      ? "border-rose-500/35 bg-rose-500/10 text-rose-300"
      : "border-rose-200 bg-rose-50 text-rose-700";
  }
  if (isPasswordFullyValid) {
    return isDark
      ? "border-emerald-500/30 bg-emerald-500/10 text-emerald-300"
      : "border-emerald-200 bg-emerald-50 text-emerald-700";
  }
  return isDark
    ? "border-zinc-800 bg-zinc-900/75 text-zinc-400"
    : "border-zinc-200 bg-zinc-100/80 text-zinc-600";
}

export interface PasswordStrengthHintProps {
  isDark: boolean;
  isVisible: boolean;
  evaluation: PasswordEvaluation;
}

/** Полоски надежности и список недостающих требований к паролю. */
export const PasswordStrengthHint: React.FC<PasswordStrengthHintProps> = ({
  isDark,
  isVisible,
  evaluation,
}) => {
  const {
    ruleNoBadDigits,
    missingRequirements,
    isPasswordFullyValid,
    bar1Fill,
    bar2Fill,
    bar3Fill,
  } = evaluation;

  return (
    <AnimatePresence initial={false}>
      {isVisible && (
        <motion.div
          key="pwd-battery-hint"
          initial={{ opacity: 0, height: 0, marginTop: 0 }}
          animate={{ opacity: 1, height: "auto", marginTop: 8 }}
          exit={{ opacity: 0, height: 0, marginTop: 0 }}
          transition={{ type: "spring", stiffness: 340, damping: 30 }}
          className="overflow-hidden"
        >
          <div className="space-y-2 pt-0.5">
            <div className="grid grid-cols-3 gap-2">
              {[
                {
                  id: "bar-1",
                  fill: bar1Fill,
                  gradient:
                    "linear-gradient(90deg, #ef4444 0%, #f97316 100%)",
                },
                {
                  id: "bar-2",
                  fill: bar2Fill,
                  gradient:
                    "linear-gradient(90deg, #f97316 0%, #eab308 55%, #22c55e 100%)",
                },
                {
                  id: "bar-3",
                  fill: bar3Fill,
                  gradient:
                    "linear-gradient(90deg, #22c55e 0%, #10b981 100%)",
                },
              ].map((seg) => (
                <div
                  key={seg.id}
                  className={cn(
                    "h-2 w-full overflow-hidden rounded-full",
                    isDark ? "bg-zinc-800/90" : "bg-zinc-200",
                  )}
                >
                  <motion.div
                    initial={{ width: "0%" }}
                    animate={{ width: `${seg.fill}%` }}
                    transition={{
                      type: "spring",
                      stiffness: 260,
                      damping: 28,
                    }}
                    className="h-full rounded-full"
                    style={{ background: seg.gradient }}
                  />
                </div>
              ))}
            </div>

            <motion.div
              layout
              className={cn(
                "flex items-start gap-2 rounded-xl border px-3 py-2 text-[11px] leading-snug transition-colors",
                getPasswordHintBannerClasses(
                  ruleNoBadDigits,
                  isPasswordFullyValid,
                  isDark,
                ),
              )}
            >
              {isPasswordFullyValid ? (
                <>
                  <CheckCircle2 className="mt-0.5 h-3.5 w-3.5 shrink-0 text-emerald-400" />
                  <span>Надёжный пароль — все требования выполнены</span>
                </>
              ) : (
                <>
                  <AlertCircle
                    className={cn(
                      "mt-0.5 h-3.5 w-3.5 shrink-0",
                      !ruleNoBadDigits ? "text-rose-400" : "text-amber-400",
                    )}
                  />
                  <span>
                    <strong
                      className={
                        isDark ? "text-zinc-200" : "text-zinc-800"
                      }
                    >
                      Добавьте:{" "}
                    </strong>
                    {missingRequirements.join(" • ")}
                  </span>
                </>
              )}
            </motion.div>
          </div>
        </motion.div>
      )}
    </AnimatePresence>
  );
};

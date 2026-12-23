import React from "react";
import { AnimatePresence, motion } from "framer-motion";
import { AlertCircle, CheckCircle2 } from "lucide-react";
import { cn } from "../../lib/utils";

function getBannerTone(isError: boolean, isDark: boolean): string {
  if (isError) {
    return isDark
      ? "border-red-500/30 bg-red-500/10 text-red-300"
      : "border-red-200 bg-red-50 text-red-600";
  }
  return isDark
    ? "border-emerald-500/30 bg-emerald-500/10 text-emerald-300"
    : "border-emerald-200 bg-emerald-50 text-emerald-700";
}

export interface AuthBannerProps {
  isDark: boolean;
  errorMsg: string | null;
  successMsg: string | null;
}

/** Сообщение об ошибке или успехе над формой. */
export const AuthBanner: React.FC<AuthBannerProps> = ({ isDark, errorMsg, successMsg }) => {
  const text = errorMsg ?? successMsg;
  const isError = errorMsg !== null;
  const Icon = isError ? AlertCircle : CheckCircle2;
  return (
    <AnimatePresence mode="popLayout">
      {text && (
        <motion.div
          key={isError ? "err-banner" : "ok-banner"}
          role={isError ? "alert" : "status"}
          initial={{ opacity: 0, y: -6, scale: 0.98 }}
          animate={{ opacity: 1, y: 0, scale: 1 }}
          exit={{ opacity: 0, y: -6, scale: 0.98 }}
          transition={{ duration: 0.16 }}
          className={cn(
            "mb-4 flex items-center gap-2.5 rounded-xl border px-3.5 py-2.5 text-xs font-medium",
            getBannerTone(isError, isDark),
          )}
        >
          <Icon className="h-4 w-4 shrink-0" />
          <span>{text}</span>
        </motion.div>
      )}
    </AnimatePresence>
  );
};

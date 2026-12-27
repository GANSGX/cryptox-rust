import React from "react";
import { AnimatePresence, motion } from "framer-motion";
import { AlertCircle, UploadCloud } from "lucide-react";
import { cn } from "../../lib/utils";

export interface AttachmentNoticesProps {
  isDark: boolean;
  isDragging: boolean;
  notice: string | null;
}

export const AttachmentNotices: React.FC<AttachmentNoticesProps> = ({
  isDark,
  isDragging,
  notice,
}) => (
  <>
    <AnimatePresence>
      {isDragging && (
        <motion.div
          key="attachment-drop-overlay"
          initial={{ opacity: 0, scale: 0.985 }}
          animate={{ opacity: 1, scale: 1 }}
          exit={{ opacity: 0, scale: 0.985 }}
          transition={{ duration: 0.16 }}
          className={cn(
            "pointer-events-none absolute inset-3 z-40 flex flex-col items-center justify-center gap-3 rounded-[28px] border-2 border-dashed backdrop-blur-sm",
            isDark
              ? "border-sky-400/70 bg-[#0d1b2a]/70 text-sky-200"
              : "border-sky-500/70 bg-sky-50/80 text-sky-700",
          )}
        >
          <UploadCloud className="h-12 w-12" />
          <p className="text-[16px] font-semibold">Отпустите, чтобы отправить файл</p>
        </motion.div>
      )}
    </AnimatePresence>

    <AnimatePresence>
      {notice && (
        <motion.div
          key="attachment-notice"
          initial={{ opacity: 0, y: -12, scale: 0.95 }}
          animate={{ opacity: 1, y: 0, scale: 1 }}
          exit={{ opacity: 0, y: -12, scale: 0.95 }}
          transition={{ type: "spring", stiffness: 460, damping: 30 }}
          className="pointer-events-none absolute inset-x-4 top-[92px] z-50 flex justify-center"
        >
          <div
            role="alert"
            className={cn(
              "flex max-w-[360px] items-center gap-3 rounded-[18px] border px-4 py-3 text-[14px] leading-snug font-medium shadow-2xl backdrop-blur-xl",
              isDark
                ? "border-zinc-800/90 bg-[#17171f]/95 text-zinc-100"
                : "border-zinc-200 bg-white/95 text-zinc-800",
            )}
          >
            <AlertCircle className="h-5 w-5 shrink-0 text-rose-500" />
            <span className="min-w-0 text-balance [overflow-wrap:anywhere]">{notice}</span>
          </div>
        </motion.div>
      )}
    </AnimatePresence>
  </>
);

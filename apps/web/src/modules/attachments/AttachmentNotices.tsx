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
          className="pointer-events-none absolute top-[92px] left-1/2 z-50 -translate-x-1/2"
        >
          <div className="flex items-center gap-2 rounded-full border border-rose-500/30 bg-[#2a1418]/95 px-4 py-2 text-[13.5px] font-medium text-rose-200 shadow-xl backdrop-blur-xl">
            <AlertCircle className="h-4 w-4 shrink-0" />
            <span>{notice}</span>
          </div>
        </motion.div>
      )}
    </AnimatePresence>
  </>
);

import React, { useEffect, useState } from "react";
import { AnimatePresence, motion } from "framer-motion";
import { FileText, X } from "lucide-react";
import { cn } from "../../lib/utils";
import type { AttachmentKind } from "../../lib/protoWire";
import { formatFileSize, type PendingAttachment } from "./attachmentUtils";
import { LoopingVideo } from "./LoopingVideo";
import { VideoPlayer } from "./VideoPlayer";

export interface AttachmentPreviewModalProps {
  isDark: boolean;
  attachment: PendingAttachment | null;
  queueLength: number;
  peerDisplayName: string;
  onToggleAsDocument: () => void;
  onCancel: () => void;
  onSend: (caption: string) => void;
}

interface PreviewDialogProps extends Omit<AttachmentPreviewModalProps, "attachment"> {
  attachment: PendingAttachment;
}

const TITLES: Partial<Record<AttachmentKind, string>> = {
  photo: "Отправить фото",
  video: "Отправить видео",
  animation: "Отправить видео",
};

const PANEL_SPRING = { type: "spring" as const, stiffness: 460, damping: 32, mass: 0.7 };

const PreviewDialog: React.FC<PreviewDialogProps> = ({
  isDark,
  attachment,
  queueLength,
  peerDisplayName,
  onToggleAsDocument,
  onCancel,
  onSend,
}) => {
  const [caption, setCaption] = useState("");
  const { kind, mediaKind } = attachment;
  const previewUrl = attachment.previewUrl ?? undefined;
  const title = TITLES[kind] ?? "Отправить файл";
  const mediaLabel = mediaKind === "photo" ? "Как фото" : "Как видео";

  useEffect(() => {
    const onKey = (ev: KeyboardEvent) => {
      if (ev.key !== "Escape") return;
      ev.stopImmediatePropagation();
      onCancel();
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, [onCancel]);

  const submit = (ev: React.FormEvent) => {
    ev.preventDefault();
    onSend(caption);
  };

  return (
    <motion.div
      initial={{ opacity: 0 }}
      animate={{ opacity: 1 }}
      exit={{ opacity: 0 }}
      transition={{ duration: 0.16 }}
      className="fixed inset-0 z-[70] flex items-center justify-center p-4"
    >
      <button
        type="button"
        aria-label="Закрыть окно отправки"
        onClick={onCancel}
        className="absolute inset-0 cursor-default bg-black/60 backdrop-blur-sm"
      />
      <motion.form
        onSubmit={submit}
        initial={{ opacity: 0, scale: 0.92, y: 14 }}
        animate={{ opacity: 1, scale: 1, y: 0 }}
        exit={{ opacity: 0, scale: 0.94, y: 10 }}
        transition={PANEL_SPRING}
        className={cn(
          "relative z-10 flex w-[440px] max-w-full flex-col overflow-hidden rounded-[22px] border shadow-2xl",
          isDark
            ? "border-zinc-800/90 bg-[#17171f] text-zinc-100"
            : "border-zinc-200 bg-white text-zinc-900",
        )}
      >
        <div className="flex items-center gap-3 px-4 pt-3.5 pb-2">
          <button
            type="button"
            onClick={onCancel}
            aria-label="Отмена"
            className="flex h-8 w-8 items-center justify-center rounded-full text-zinc-400 transition-colors hover:bg-white/[0.08] hover:text-zinc-100 cursor-pointer"
          >
            <X className="h-5 w-5" />
          </button>
          <div className="min-w-0 flex-1">
            <p className="truncate text-[16px] font-semibold">{title}</p>
            <p className="truncate text-[12.5px] text-zinc-400">
              {peerDisplayName}
              {queueLength > 1 ? ` · ещё ${queueLength - 1}` : ""}
            </p>
          </div>
          {mediaKind && (
            <button
              type="button"
              onClick={onToggleAsDocument}
              className="rounded-full px-3 py-1.5 text-[12.5px] font-semibold text-sky-400 transition-colors hover:bg-sky-500/10 cursor-pointer"
            >
              {kind === "document" ? mediaLabel : "Как файл"}
            </button>
          )}
        </div>

        <div className="px-4 pb-3">
          {kind === "photo" && (
            <img
              src={previewUrl}
              alt={attachment.file.name}
              draggable={false}
              className="max-h-[52vh] w-full rounded-2xl bg-black/30 object-contain"
            />
          )}
          {kind === "video" && previewUrl && (
            <VideoPlayer
              url={previewUrl}
              label={attachment.file.name}
              className="rounded-2xl"
              videoClassName="max-h-[52vh] w-full"
            />
          )}
          {kind === "animation" && previewUrl && (
            <LoopingVideo
              url={previewUrl}
              label={attachment.file.name}
              className="max-h-[52vh] w-full rounded-2xl bg-black/30 object-contain"
            />
          )}
          {kind === "document" && (
            <div
              className={cn(
                "flex items-center gap-3.5 rounded-2xl p-3.5",
                isDark ? "bg-zinc-900/80" : "bg-zinc-100",
              )}
            >
              <div className="flex h-[52px] w-[52px] shrink-0 items-center justify-center rounded-[14px] bg-sky-500 text-white">
                <FileText className="h-6 w-6" />
              </div>
              <div className="min-w-0 flex-1">
                <p className="truncate text-[15px] font-semibold">{attachment.file.name}</p>
                <p className="text-[13px] text-zinc-400">
                  {formatFileSize(attachment.file.size)}
                </p>
              </div>
            </div>
          )}
        </div>

        <div className="px-4 pb-3">
          <input
            autoFocus
            type="text"
            value={caption}
            maxLength={1024}
            onChange={(e) => setCaption(e.target.value)}
            placeholder="Добавить подпись..."
            aria-label="Подпись к вложению"
            className={cn(
              "h-11 w-full rounded-xl border bg-transparent px-3.5 text-[15px] outline-none transition-colors focus:border-sky-500/70",
              isDark
                ? "border-zinc-800 placeholder:text-zinc-500"
                : "border-zinc-200 placeholder:text-zinc-400",
            )}
          />
        </div>

        <div className="flex items-center justify-end gap-2 px-4 pb-4">
          <button
            type="button"
            onClick={onCancel}
            className="h-10 rounded-full px-5 text-[14px] font-semibold text-sky-400 transition-colors hover:bg-sky-500/10 cursor-pointer"
          >
            Отмена
          </button>
          <button
            type="submit"
            className="h-10 rounded-full bg-sky-500 px-6 text-[14px] font-semibold text-white shadow-md transition-colors hover:bg-sky-400 active:scale-[0.97] cursor-pointer"
          >
            Отправить
          </button>
        </div>
      </motion.form>
    </motion.div>
  );
};

export const AttachmentPreviewModal: React.FC<AttachmentPreviewModalProps> = ({
  attachment,
  ...rest
}) => (
  <AnimatePresence>
    {attachment && <PreviewDialog key={attachment.id} attachment={attachment} {...rest} />}
  </AnimatePresence>
);

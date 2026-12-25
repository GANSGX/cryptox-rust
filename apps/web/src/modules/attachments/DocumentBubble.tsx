import React from "react";
import { Download } from "lucide-react";
import { cn } from "../../lib/utils";
import { formatFileSize, getFileExtension } from "./attachmentUtils";
import type { AttachmentBubbleProps } from "./AttachmentBubbleContent";
import { AttachmentCaption, MessageTimeBadge } from "./MessageTimeBadge";
import { ProgressRing } from "./ProgressRing";
import { useAttachmentBlob } from "./useAttachmentBlob";

const FoldedDocumentIcon: React.FC<{ ext: string; isMine: boolean; isDark: boolean }> = ({
  ext,
  isMine,
  isDark,
}) => {
  let cardTone = "bg-sky-500 text-white";
  if (isMine) {
    cardTone = "bg-white text-[#2b5278]";
  } else if (isDark) {
    cardTone = "bg-sky-500/90 text-white";
  }

  return (
    <div
      className={cn(
        "relative flex h-[48px] w-[42px] shrink-0 items-end justify-center overflow-hidden rounded-[10px] pb-1.5 shadow-xs",
        cardTone,
      )}
      style={{
        clipPath: "polygon(0 0, calc(100% - 12px) 0, 100% 12px, 100% 100%, 0 100%)",
      }}
    >
      <span
        aria-hidden="true"
        className="absolute top-0 right-0 h-[12px] w-[12px] rounded-bl-[4px] bg-black/18"
      />
      <span className="max-w-[36px] truncate px-1 text-[9.5px] font-extrabold tracking-tight">
        {ext || "FILE"}
      </span>
    </div>
  );
};

export const DocumentBubble: React.FC<AttachmentBubbleProps> = ({
  message,
  peerUsername,
  isMine,
  isDark,
  uploadRatio,
}) => {
  const fileName = message.attachment_file_name || "document";
  const totalBytes = message.attachment_total_bytes ?? 0;
  const caption = message.decrypted_text.trim();
  const blob = useAttachmentBlob({ message, peerUsername, autoLoad: false });
  const isTransferring = uploadRatio !== undefined || blob.isLoading;
  const activeRatio = uploadRatio ?? blob.progress;

  const handleDownloadDocument = async () => {
    if (uploadRatio !== undefined || blob.isLoading) return;
    const readyUrl = blob.url ?? (await blob.load());
    if (!readyUrl) return;
    const link = document.createElement("a");
    link.href = readyUrl;
    link.download = fileName;
    document.body.appendChild(link);
    link.click();
    link.remove();
  };

  const sizeLabel = formatFileSize(totalBytes);
  const subtitle = isTransferring
    ? `${Math.round(activeRatio * 100)}% · ${sizeLabel}`
    : sizeLabel;

  return (
    <div className="min-w-[210px] max-w-[340px]">
      <button
        type="button"
        onClick={() => void handleDownloadDocument()}
        aria-label={`Скачать файл ${fileName}`}
        className="group flex w-full items-center gap-3 text-left cursor-pointer"
      >
        <div className="relative flex items-center justify-center">
          {isTransferring ? (
            <div className="flex h-[48px] w-[42px] items-center justify-center rounded-[10px] bg-black/20 text-white">
              <ProgressRing progress={activeRatio} size={30} />
            </div>
          ) : (
            <div className="relative">
              <FoldedDocumentIcon
                ext={getFileExtension(fileName)}
                isMine={isMine}
                isDark={isDark}
              />
              <span className="pointer-events-none absolute inset-0 flex items-center justify-center rounded-[10px] bg-black/45 text-white opacity-0 transition-opacity group-hover:opacity-100">
                <Download className="h-4 w-4" />
              </span>
            </div>
          )}
        </div>

        <div className="min-w-0 flex-1">
          <p className="truncate text-[15px] font-semibold leading-snug">{fileName}</p>
          <div className="mt-0.5 flex items-center justify-between gap-3">
            <span
              className={cn(
                "truncate text-[12.5px]",
                isMine ? "text-sky-100/80" : "text-zinc-400",
              )}
            >
              {blob.hasError ? "Ошибка загрузки — нажмите снова" : subtitle}
            </span>
            {!caption && <MessageTimeBadge message={message} isMine={isMine} />}
          </div>
        </div>
      </button>

      {caption && <AttachmentCaption message={message} isMine={isMine} className="mt-2" />}
    </div>
  );
};

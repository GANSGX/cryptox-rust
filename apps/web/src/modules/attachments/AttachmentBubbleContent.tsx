import React from "react";
import { AlertCircle, Check, CheckCheck, Download } from "lucide-react";
import { type ClientDecryptedMessageItem } from "../../lib/protoWire";
import { cn } from "../../lib/utils";
import { formatShortTime } from "../messaging/chatFormatters";
import {
  computePhotoDisplaySize,
  formatFileSize,
  getFileExtension,
} from "./attachmentUtils";
import { type LightboxState } from "./ImageLightbox";
import { ProgressRing } from "./ProgressRing";
import { useAttachmentBlob, useThumbObjectUrl } from "./useAttachmentBlob";

export interface AttachmentBubbleContentProps {
  message: ClientDecryptedMessageItem;
  activeUsername: string;
  peerUsername: string;
  isMine: boolean;
  isDark: boolean;
  uploadRatio?: number;
  onOpenLightbox: (state: LightboxState) => void;
}

const TimeStatusBadge: React.FC<{
  timestampMs: number;
  isEdited: boolean;
  isMine: boolean;
  isReadByPeer: boolean;
  overImage?: boolean;
}> = ({ timestampMs, isEdited, isMine, isReadByPeer, overImage = false }) => {
  let toneClass = "text-zinc-400";
  if (overImage) {
    toneClass = "rounded-full bg-black/52 px-2 py-0.5 text-white backdrop-blur-md";
  } else if (isMine) {
    toneClass = "text-sky-100/75";
  }

  let readIcon: React.ReactNode = null;
  if (isMine) {
    readIcon = isReadByPeer ? (
      <CheckCheck
        className={cn("h-3.5 w-3.5", overImage ? "text-white" : "text-sky-300")}
      />
    ) : (
      <Check className="h-3.5 w-3.5 opacity-80" />
    );
  }

  return (
    <span
      className={cn(
        "inline-flex shrink-0 select-none items-center gap-1 text-[11.5px] leading-none",
        toneClass,
      )}
    >
      {isEdited && <span className="italic opacity-80">изм.</span>}
      <span>{formatShortTime(timestampMs)}</span>
      {readIcon}
    </span>
  );
};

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

export const AttachmentBubbleContent: React.FC<AttachmentBubbleContentProps> = ({
  message,
  activeUsername,
  peerUsername,
  isMine,
  isDark,
  uploadRatio,
  onOpenLightbox,
}) => {
  const mediaId = message.attachment_media_id ?? "";
  const isPhoto = message.attachment_kind === "photo";
  const fileName = message.attachment_file_name || (isPhoto ? "photo.jpg" : "document");
  const mimeType = message.attachment_mime_type || "application/octet-stream";
  const totalChunks = Math.max(1, message.attachment_total_chunks ?? 1);
  const totalBytes = message.attachment_total_bytes ?? 0;
  const caption = message.decrypted_text.trim();

  const blob = useAttachmentBlob({
    activeUsername,
    peerUsername,
    mediaId,
    mimeType,
    totalChunks,
    autoLoad: isPhoto && uploadRatio === undefined,
  });
  const thumbUrl = useThumbObjectUrl(message.attachment_thumb_jpeg);

  const isTransferring = uploadRatio !== undefined || blob.isLoading;
  const activeRatio = uploadRatio ?? blob.progress;

  if (isPhoto) {
    const { w, h } = computePhotoDisplaySize(
      message.attachment_width ?? 0,
      message.attachment_height ?? 0,
    );
    const displaySrc = blob.url ?? thumbUrl;

    const handlePhotoClick = async () => {
      if (uploadRatio !== undefined) return;
      const readyUrl = blob.url ?? (await blob.load());
      if (readyUrl) {
        onOpenLightbox({ url: readyUrl, fileName });
      }
    };

    return (
      <div ref={blob.observeRef} style={{ width: w }} className="max-w-full">
        <button
          type="button"
          onClick={() => void handlePhotoClick()}
          aria-label={`Открыть фото ${fileName}`}
          style={{ height: h }}
          className={cn(
            "group relative block w-full overflow-hidden bg-black/25 text-left cursor-pointer",
            caption ? "rounded-t-[15px] rounded-b-[6px]" : "rounded-[15px]",
          )}
        >
          {displaySrc && (
            <img
              src={displaySrc}
              alt={fileName}
              draggable={false}
              className={cn(
                "h-full w-full object-cover transition-[filter,transform] duration-300 group-hover:scale-[1.01]",
                !blob.url && "scale-105 blur-md",
              )}
            />
          )}

          {isTransferring && (
            <div className="absolute inset-0 flex items-center justify-center bg-black/25">
              <div className="flex h-12 w-12 items-center justify-center rounded-full bg-black/55 text-white backdrop-blur-md">
                <ProgressRing progress={activeRatio} size={36} />
              </div>
            </div>
          )}

          {blob.hasError && !isTransferring && (
            <div className="absolute inset-0 flex flex-col items-center justify-center gap-1 bg-black/45 text-xs text-rose-200">
              <AlertCircle className="h-5 w-5" />
              <span>Повторить загрузку</span>
            </div>
          )}

          {!caption && (
            <div className="pointer-events-none absolute right-2 bottom-2">
              <TimeStatusBadge
                timestampMs={message.timestamp_ms}
                isEdited={message.is_edited}
                isMine={isMine}
                isReadByPeer={message.is_read_by_peer}
                overImage
              />
            </div>
          )}
        </button>

        {caption && (
          <div className="px-2.5 pt-1.5 pb-1 text-[15px] leading-[1.35] whitespace-pre-wrap break-words">
            <span>{caption}</span>
            <span className="float-right mt-1.5 ml-2.5 translate-y-[2px]">
              <TimeStatusBadge
                timestampMs={message.timestamp_ms}
                isEdited={message.is_edited}
                isMine={isMine}
                isReadByPeer={message.is_read_by_peer}
              />
            </span>
          </div>
        )}
      </div>
    );
  }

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
            {!caption && (
              <TimeStatusBadge
                timestampMs={message.timestamp_ms}
                isEdited={message.is_edited}
                isMine={isMine}
                isReadByPeer={message.is_read_by_peer}
              />
            )}
          </div>
        </div>
      </button>

      {caption && (
        <div className="mt-2 text-[15px] leading-[1.35] whitespace-pre-wrap break-words">
          <span>{caption}</span>
          <span className="float-right mt-1.5 ml-2.5 translate-y-[2px]">
            <TimeStatusBadge
              timestampMs={message.timestamp_ms}
              isEdited={message.is_edited}
              isMine={isMine}
              isReadByPeer={message.is_read_by_peer}
            />
          </span>
        </div>
      )}
    </div>
  );
};

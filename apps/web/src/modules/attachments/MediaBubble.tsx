import React from "react";
import { AlertCircle, Play } from "lucide-react";
import { cn } from "../../lib/utils";
import type { AttachmentBubbleContentProps } from "./AttachmentBubbleContent";
import { computePhotoDisplaySize, formatDuration } from "./attachmentUtils";
import { LoopingVideo } from "./LoopingVideo";
import { AttachmentCaption, MessageTimeBadge } from "./MessageTimeBadge";
import type { LightboxState } from "./MediaLightbox";
import { ProgressRing } from "./ProgressRing";
import { useAttachmentBlob, useThumbObjectUrl } from "./useAttachmentBlob";

/** Тяжелые файлы не скачиваются сами, только по нажатию. */
const AUTO_LOAD_MAX_BYTES = 10 * 1024 * 1024;

const LABELS: Record<LightboxState["kind"], string> = {
  photo: "Открыть фото",
  video: "Смотреть видео",
  animation: "Открыть гифку",
};
const DEFAULT_NAMES: Record<LightboxState["kind"], string> = {
  photo: "photo.jpg",
  video: "video.mp4",
  animation: "video.mp4",
};

function mediaKindOf(raw: string | undefined): LightboxState["kind"] {
  return raw === "video" || raw === "animation" ? raw : "photo";
}

/** Фото, видео или гифка в ленте. */
export const MediaBubble: React.FC<AttachmentBubbleContentProps> = ({
  message,
  peerUsername,
  isMine,
  uploadRatio,
  onOpenLightbox,
}) => {
  const kind = mediaKindOf(message.attachment_kind);
  const fileName = message.attachment_file_name || DEFAULT_NAMES[kind];
  const caption = message.decrypted_text.trim();
  const isSending = uploadRatio !== undefined;
  const isLight = (message.attachment_total_bytes ?? 0) <= AUTO_LOAD_MAX_BYTES;

  const blob = useAttachmentBlob({
    message,
    peerUsername,
    autoLoad: kind !== "video" && isLight && !isSending,
  });
  const thumbUrl = useThumbObjectUrl(message.attachment_thumb_jpeg);
  const isTransferring = isSending || blob.isLoading;
  const { w, h } = computePhotoDisplaySize(
    message.attachment_width ?? 0,
    message.attachment_height ?? 0,
  );

  const isPhotoReady = kind === "photo" && blob.url !== null;
  const stillUrl = isPhotoReady ? blob.url : thumbUrl;
  const isLooping = kind === "animation" && blob.url !== null;
  const canPlay = kind !== "photo" && !isLooping && !isTransferring && !blob.hasError;

  const open = async () => {
    if (isSending) return;
    const url = blob.url ?? (await blob.load());
    if (url) onOpenLightbox({ url, fileName, kind });
  };

  return (
    <div ref={blob.observeRef} style={{ width: w }} className="max-w-full">
      <button
        type="button"
        onClick={() => void open()}
        aria-label={`${LABELS[kind]} ${fileName}`}
        style={{ height: h }}
        className={cn(
          "group relative block w-full overflow-hidden bg-black/25 text-left cursor-pointer",
          caption ? "rounded-t-[15px] rounded-b-[6px]" : "rounded-[15px]",
        )}
      >
        {stillUrl && !isLooping && (
          <img
            src={stillUrl}
            alt={fileName}
            draggable={false}
            className={cn(
              "h-full w-full object-cover transition-[filter,transform] duration-300 group-hover:scale-[1.01]",
              kind === "photo" && !isPhotoReady && "scale-105 blur-md",
            )}
          />
        )}
        {isLooping && blob.url && (
          <LoopingVideo url={blob.url} label={fileName} className="h-full w-full object-cover" />
        )}

        {canPlay && (
          <span className="absolute inset-0 flex items-center justify-center">
            <span className="flex h-12 w-12 items-center justify-center rounded-full bg-black/55 text-white backdrop-blur-md">
              <Play className="ml-0.5 h-6 w-6 fill-current" />
            </span>
          </span>
        )}

        {isTransferring && (
          <span className="absolute inset-0 flex items-center justify-center bg-black/25">
            <span className="flex h-12 w-12 items-center justify-center rounded-full bg-black/55 text-white backdrop-blur-md">
              <ProgressRing progress={uploadRatio ?? blob.progress} size={36} />
            </span>
          </span>
        )}

        {blob.hasError && !isTransferring && (
          <span className="absolute inset-0 flex flex-col items-center justify-center gap-1 bg-black/45 text-xs text-rose-200">
            <AlertCircle className="h-5 w-5" />
            <span>Повторить загрузку</span>
          </span>
        )}

        {kind === "video" && (
          <span className="pointer-events-none absolute top-2 left-2 rounded-full bg-black/52 px-2 py-1 text-[11.5px] leading-none text-white backdrop-blur-md">
            {formatDuration(message.attachment_duration_ms ?? 0)}
          </span>
        )}

        {!caption && (
          <span className="pointer-events-none absolute right-2 bottom-2">
            <MessageTimeBadge message={message} isMine={isMine} overImage />
          </span>
        )}
      </button>

      {caption && (
        <AttachmentCaption message={message} isMine={isMine} className="px-2.5 pt-1.5 pb-1" />
      )}
    </div>
  );
};

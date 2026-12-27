import { useCallback, useEffect, useMemo, useState } from "react";
import type { ClientDecryptedMessageItem } from "../../lib/protoWire";
import {
  downloadAttachmentBlobUrl,
  getCachedAttachmentUrl,
  subscribeAttachmentProgress,
} from "./attachmentTransfer";
import { isSafeThumb } from "./imageSize";

export interface UseAttachmentBlobParams {
  message: ClientDecryptedMessageItem;
  peerUsername: string;
  /** Загружать автоматически, когда элемент попадает в область видимости (фото). */
  autoLoad: boolean;
}

export function useAttachmentBlob({
  message,
  peerUsername,
  autoLoad,
}: UseAttachmentBlobParams) {
  const mediaId = message.attachment_media_id ?? "";
  const [url, setUrl] = useState<string | null>(
    () => getCachedAttachmentUrl(mediaId) ?? null,
  );
  const [progress, setProgress] = useState(0);
  const [isLoading, setIsLoading] = useState(false);
  const [hasError, setHasError] = useState(false);
  const [observedEl, setObservedEl] = useState<HTMLElement | null>(null);

  useEffect(() => subscribeAttachmentProgress(mediaId, setProgress), [mediaId]);

  const load = useCallback(async (): Promise<string | null> => {
    const cached = getCachedAttachmentUrl(mediaId);
    if (cached) {
      setUrl(cached);
      return cached;
    }
    setIsLoading(true);
    setHasError(false);
    try {
      const source = {
        peer: peerUsername,
        messageId: message.message_id,
        mediaId,
        mediaKey: message.attachment_media_key ?? new Uint8Array(0),
        totalChunks: message.attachment_total_chunks ?? 0,
        totalBytes: message.attachment_total_bytes ?? 0,
      };
      const blobUrl = await downloadAttachmentBlobUrl(
        source,
        message.attachment_kind,
        message.attachment_mime_type ?? "",
      );
      setUrl(blobUrl);
      return blobUrl;
    } catch {
      setHasError(true);
      return null;
    } finally {
      setIsLoading(false);
    }
  }, [message, peerUsername, mediaId]);

  useEffect(() => {
    if (!autoLoad || url || !observedEl) return;
    const observer = new IntersectionObserver(
      (entries) => {
        if (entries.some((e) => e.isIntersecting)) {
          observer.disconnect();
          void load();
        }
      },
      { rootMargin: "240px" },
    );
    observer.observe(observedEl);
    return () => observer.disconnect();
  }, [autoLoad, url, observedEl, load]);

  return { url, progress, isLoading, hasError, load, observeRef: setObservedEl };
}

/** Создаёт `blob:` URL для мини-превью (`attachment_thumb_jpeg`) и освобождает его при размонтировании. */
export function useThumbObjectUrl(bytes: Uint8Array | undefined): string | null {
  const url = useMemo(() => {
    if (!bytes || !isSafeThumb(bytes)) return null;
    return URL.createObjectURL(new Blob([bytes as BlobPart], { type: "image/jpeg" }));
  }, [bytes]);
  useEffect(() => {
    return () => {
      if (url) URL.revokeObjectURL(url);
    };
  }, [url]);
  return url;
}

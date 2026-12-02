import { useCallback, useEffect, useMemo, useState } from "react";
import {
  downloadAttachmentBlobUrl,
  getCachedAttachmentUrl,
  subscribeAttachmentProgress,
} from "./attachmentTransfer";

export interface UseAttachmentBlobParams {
  activeUsername: string;
  peerUsername: string;
  mediaId: string;
  mimeType: string;
  totalChunks: number;
  /** Загружать автоматически, когда элемент попадает в область видимости (фото). */
  autoLoad: boolean;
}

export function useAttachmentBlob({
  activeUsername,
  peerUsername,
  mediaId,
  mimeType,
  totalChunks,
  autoLoad,
}: UseAttachmentBlobParams) {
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
      const blobUrl = await downloadAttachmentBlobUrl({
        activeUsername,
        peerUsername,
        mediaId,
        mimeType,
        totalChunks,
      });
      setUrl(blobUrl);
      return blobUrl;
    } catch {
      setHasError(true);
      return null;
    } finally {
      setIsLoading(false);
    }
  }, [activeUsername, peerUsername, mediaId, mimeType, totalChunks]);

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
    if (!bytes || bytes.length === 0) return null;
    return URL.createObjectURL(new Blob([bytes as BlobPart], { type: "image/jpeg" }));
  }, [bytes]);
  useEffect(() => {
    return () => {
      if (url) URL.revokeObjectURL(url);
    };
  }, [url]);
  return url;
}

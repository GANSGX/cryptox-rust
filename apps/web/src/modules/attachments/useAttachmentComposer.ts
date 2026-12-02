import { useCallback, useEffect, useRef, useState } from "react";
import { stageAttachmentFile, type PendingAttachment } from "./attachmentUtils";

export function useAttachmentComposer(
  onSend: (att: PendingAttachment, caption: string) => void | Promise<void>,
  enabled: boolean,
) {
  const [queue, setQueue] = useState<PendingAttachment[]>([]);
  const [notice, setNotice] = useState<string | null>(null);
  const noticeTimerRef = useRef<number | undefined>(undefined);

  const showNotice = useCallback((message: string) => {
    setNotice(message);
    window.clearTimeout(noticeTimerRef.current);
    noticeTimerRef.current = window.setTimeout(() => setNotice(null), 3200);
  }, []);

  useEffect(() => () => window.clearTimeout(noticeTimerRef.current), []);

  const stageFiles = useCallback(
    async (files: File[], forceDocument = false) => {
      if (!enabled || files.length === 0) return;
      const staged: PendingAttachment[] = [];
      for (const file of files) {
        const result = await stageAttachmentFile(file, forceDocument);
        if (result.ok) {
          staged.push(result.item);
        } else {
          showNotice(result.reason);
        }
      }
      if (staged.length > 0) {
        setQueue((prev) => [...prev, ...staged]);
      }
    },
    [enabled, showNotice],
  );

  const releasePreview = (att: PendingAttachment | undefined) => {
    if (att?.previewUrl) URL.revokeObjectURL(att.previewUrl);
  };

  const confirmCurrent = (caption: string) => {
    const att = queue[0];
    if (!att) return;
    setQueue((prev) => prev.slice(1));
    releasePreview(att);
    void onSend(att, caption);
  };

  const cancelCurrent = () => {
    releasePreview(queue[0]);
    setQueue((prev) => prev.slice(1));
  };

  const toggleCurrentAsDocument = () => {
    setQueue((prev) =>
      prev.map((att, idx) => {
        if (idx !== 0 || !att.isImage) return att;
        return { ...att, kind: att.kind === "photo" ? "document" : "photo" };
      }),
    );
  };

  return {
    current: queue[0] ?? null,
    queueLength: queue.length,
    notice,
    showNotice,
    stageFiles,
    confirmCurrent,
    cancelCurrent,
    toggleCurrentAsDocument,
  };
}

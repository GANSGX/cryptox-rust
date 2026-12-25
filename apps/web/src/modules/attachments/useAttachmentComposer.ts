import { useCallback, useState } from "react";
import { ATTACHMENT_MAX_BYTES } from "../../lib/e2ee/media";
import { stageAttachmentFile, type PendingAttachment } from "./attachmentUtils";

export function useAttachmentComposer(
  onSend: (att: PendingAttachment, caption: string) => void | Promise<void>,
  enabled: boolean,
  showNotice: (message: string) => void,
) {
  const [queue, setQueue] = useState<PendingAttachment[]>([]);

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
    const att = queue[0];
    if (att && att.kind !== "document" && att.file.size > ATTACHMENT_MAX_BYTES) {
      showNotice(`Файл «${att.file.name}» больше 50 МБ`);
      return;
    }
    setQueue((prev) =>
      prev.map((item, idx) => {
        if (idx !== 0 || !item.mediaKind) return item;
        return { ...item, kind: item.kind === "document" ? item.mediaKind : "document" };
      }),
    );
  };

  return {
    current: queue[0] ?? null,
    queueLength: queue.length,
    stageFiles,
    confirmCurrent,
    cancelCurrent,
    toggleCurrentAsDocument,
  };
}

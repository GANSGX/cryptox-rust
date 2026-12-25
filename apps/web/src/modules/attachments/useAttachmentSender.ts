import { useCallback, useState } from "react";
import { sendMessage } from "../../lib/chatApi";
import { discardMedia, newMediaSecret } from "../../lib/e2ee/media";
import { errorText } from "../../lib/errors";
import type { ClientDecryptedMessageItem } from "../../lib/protoWire";
import { createPendingMessage, replyFields } from "../messaging/messageList";
import type { MessageSending } from "../messaging/useMessageSending";
import {
  countAttachmentChunks,
  registerLocalAttachmentBlob,
  uploadAttachmentFile,
} from "./attachmentTransfer";
import { prepareAttachment, type PendingAttachment } from "./attachmentUtils";

/** Какая доля кольца загрузки отведена на обработку видео. */
const VIDEO_PREPARE_SHARE = 0.5;

export interface UseAttachmentSenderParams {
  activeUsername: string;
  selectedPeer: string;
  replyingToMessage: ClientDecryptedMessageItem | null;
  onClearReplying: () => void;
  sending: MessageSending;
}

function describeFile(file: File) {
  return {
    attachment_file_name: file.name,
    attachment_mime_type: file.type || "application/octet-stream",
    attachment_total_bytes: file.size,
    attachment_total_chunks: countAttachmentChunks(file.size),
  };
}

export function useAttachmentSender({
  activeUsername,
  selectedPeer,
  replyingToMessage,
  onClearReplying,
  sending,
}: UseAttachmentSenderParams) {
  const [uploadProgress, setUploadProgress] = useState<Record<string, number>>({});

  const setProgressFor = useCallback((mediaId: string, ratio: number | null) => {
    setUploadProgress((prev) => {
      const next = { ...prev };
      if (ratio === null) {
        delete next[mediaId];
      } else {
        next[mediaId] = ratio;
      }
      return next;
    });
  }, []);

  const sendAttachment = useCallback(
    async (att: PendingAttachment, caption: string) => {
      const peer = selectedPeer;
      if (!peer) return;

      const media = newMediaSecret();
      const { mediaId } = media;
      const isMedia = att.kind !== "document";
      const prepareShare = isMedia && att.kind !== "photo" ? VIDEO_PREPARE_SHARE : 0;
      const text = caption.trim();

      const reply = replyingToMessage;
      onClearReplying();

      const attachment = {
        attachment_media_id: mediaId,
        attachment_media_key: media.mediaKey,
        attachment_kind: att.kind,
        ...describeFile(att.file),
        attachment_width: isMedia ? att.width : 0,
        attachment_height: isMedia ? att.height : 0,
        attachment_duration_ms: isMedia ? att.durationMs : 0,
        attachment_thumb_jpeg: isMedia ? att.thumbJpeg : undefined,
      };
      registerLocalAttachmentBlob(mediaId, att.file);
      const pending = createPendingMessage(activeUsername, reply, {
        decrypted_text: text,
        ...attachment,
      });
      sending.beginSending(peer, pending);
      setProgressFor(mediaId, 0);

      try {
        const ready = await prepareAttachment(att, (ratio) =>
          setProgressFor(mediaId, ratio * prepareShare),
        );
        await uploadAttachmentFile(ready.file, media, (ratio) =>
          setProgressFor(mediaId, prepareShare + ratio * (1 - prepareShare)),
        );
        if (sending.isCancelled(pending.message_id)) {
          discardMedia(mediaId);
          return;
        }
        const sentId = await sendMessage(peer, {
          decrypted_text: text,
          ...replyFields(reply),
          ...attachment,
          ...describeFile(ready.file),
          attachment_width: ready.width,
          attachment_height: ready.height,
        });
        void sending.finishSending(peer, pending.message_id, sentId);
      } catch (err) {
        discardMedia(mediaId);
        sending.failSending(
          peer,
          pending.message_id,
          errorText(err, "Не удалось отправить файл"),
        );
      } finally {
        setProgressFor(mediaId, null);
      }
    },
    [
      activeUsername,
      selectedPeer,
      replyingToMessage,
      onClearReplying,
      sending,
      setProgressFor,
    ],
  );

  return { uploadProgress, sendAttachment };
}

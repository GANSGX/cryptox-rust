import { useCallback, useState } from "react";
import { sendMessage, type MessageContent } from "../../lib/chatApi";
import { discardMedia, newMediaSecret, type MediaSecret } from "../../lib/e2ee/media";
import { errorText } from "../../lib/errors";
import type { ClientDecryptedMessageItem } from "../../lib/protoWire";
import { createPendingMessage, replyFields } from "../shared/messageList";
import type { MessageSending } from "../shared/messageSending";
import {
  countAttachmentChunks,
  noteSentFile,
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

/** Сообщение с файлом, который ещё предстоит подготовить и загрузить. */
export interface FileMessage {
  peer: string;
  pending: ClientDecryptedMessageItem;
  media: MediaSecret;
  /** Какая доля кольца загрузки отведена на подготовку. */
  prepareShare: number;
  prepare(onProgress: (ratio: number) => void): Promise<{ file: File; content: MessageContent }>;
}

export function describeFile(file: File) {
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

  /**
   * Готовит файл, загружает его и отправляет сообщение. Ход виден на кольце загрузки.
   * `false`: сообщение не ушло.
   */
  const uploadAndSend = useCallback(
    async ({ peer, pending, media, prepareShare, prepare }: FileMessage): Promise<boolean> => {
      const { mediaId } = media;
      sending.beginSending(peer, pending);
      setProgressFor(mediaId, 0);
      try {
        const { file, content } = await prepare((ratio) =>
          setProgressFor(mediaId, ratio * prepareShare),
        );
        noteSentFile(mediaId, file);
        await uploadAttachmentFile(file, media, (ratio) =>
          setProgressFor(mediaId, prepareShare + ratio * (1 - prepareShare)),
        );
        if (sending.isCancelled(pending.message_id)) {
          discardMedia(mediaId);
          return false;
        }
        const sentId = await sendMessage(peer, content);
        void sending.finishSending(peer, pending.message_id, sentId);
        return true;
      } catch (err) {
        discardMedia(mediaId);
        sending.failSending(peer, pending.message_id, errorText(err, "Не удалось отправить файл"));
        return false;
      } finally {
        setProgressFor(mediaId, null);
      }
    },
    [sending, setProgressFor],
  );

  const sendAttachment = useCallback(
    async (att: PendingAttachment, caption: string) => {
      const peer = selectedPeer;
      if (!peer) return;

      const media = newMediaSecret();
      const isMedia = att.kind !== "document";
      const reply = replyingToMessage;
      onClearReplying();

      const content = {
        decrypted_text: caption.trim(),
        attachment_media_id: media.mediaId,
        attachment_media_key: media.mediaKey,
        attachment_kind: att.kind,
        ...describeFile(att.file),
        attachment_width: isMedia ? att.width : 0,
        attachment_height: isMedia ? att.height : 0,
        attachment_duration_ms: isMedia ? att.durationMs : 0,
        attachment_thumb_jpeg: isMedia ? att.thumbJpeg : undefined,
      };
      registerLocalAttachmentBlob(media.mediaId, att.file);
      await uploadAndSend({
        peer,
        media,
        pending: createPendingMessage(activeUsername, reply, content),
        prepareShare: isMedia && att.kind !== "photo" ? VIDEO_PREPARE_SHARE : 0,
        prepare: async (onProgress) => {
          const ready = await prepareAttachment(att, onProgress);
          return {
            file: ready.file,
            content: {
              ...content,
              ...replyFields(reply),
              ...describeFile(ready.file),
              attachment_width: ready.width,
              attachment_height: ready.height,
            },
          };
        },
      });
    },
    [activeUsername, selectedPeer, replyingToMessage, onClearReplying, uploadAndSend],
  );

  return { uploadProgress, sendAttachment, uploadAndSend };
}

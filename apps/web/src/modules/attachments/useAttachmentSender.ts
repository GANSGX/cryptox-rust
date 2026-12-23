import { useCallback, useState } from "react";
import {
  ATTACHMENT_CHUNK_SIZE_BYTES,
  callClientWireProtobuf,
  ClientWireOp,
  generateMediaIdHex,
  type ClientDecryptedMessageItem,
} from "../../lib/protoWire";
import { createPendingMessage, replyFields } from "../messaging/messageList";
import type { MessageSending } from "../messaging/useRealtimeChatSync";
import {
  countAttachmentChunks,
  discardAttachmentUpload,
  registerLocalAttachmentBlob,
  uploadAttachmentFile,
} from "./attachmentTransfer";
import type { PendingAttachment } from "./attachmentUtils";

export interface UseAttachmentSenderParams {
  activeUsername: string;
  selectedPeer: string;
  replyingToMessage: ClientDecryptedMessageItem | null;
  onClearReplying: () => void;
  sending: MessageSending;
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

      const mediaId = generateMediaIdHex();
      const file = att.file;
      const isPhoto = att.kind === "photo";
      const mimeType = file.type || "application/octet-stream";
      const totalChunks = countAttachmentChunks(file.size);
      const text = caption.trim();

      const reply = replyingToMessage;
      onClearReplying();

      const attachment = {
        attachment_media_id: mediaId,
        attachment_kind: att.kind,
        attachment_file_name: file.name,
        attachment_mime_type: mimeType,
        attachment_total_bytes: file.size,
        attachment_total_chunks: totalChunks,
        attachment_width: isPhoto ? att.width : 0,
        attachment_height: isPhoto ? att.height : 0,
        attachment_thumb_jpeg: isPhoto ? att.thumbJpeg : undefined,
      };
      registerLocalAttachmentBlob(mediaId, file);
      const pending = createPendingMessage(activeUsername, reply, {
        decrypted_text: text,
        ...attachment,
      });
      sending.beginSending(peer, pending);
      setProgressFor(mediaId, 0);

      try {
        await uploadAttachmentFile({
          file,
          mediaId,
          activeUsername,
          peerUsername: peer,
          onProgress: (ratio) => setProgressFor(mediaId, ratio),
        });
        const resp = await callClientWireProtobuf({
          op: ClientWireOp.SendChatMessage,
          caller_username: activeUsername,
          peer_username: peer,
          plaintext_message: text,
          ...replyFields(reply),
          ...attachment,
        });
        if (!resp.ok) {
          throw new Error(resp.error_message || "Не удалось отправить файл");
        }
        sending.finishSending(peer, pending.message_id_short);
      } catch (err) {
        void discardAttachmentUpload(activeUsername, mediaId);
        sending.failSending(
          peer,
          pending.message_id_short,
          err instanceof Error ? err.message : "Не удалось отправить файл",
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

  return { uploadProgress, sendAttachment, chunkSizeBytes: ATTACHMENT_CHUNK_SIZE_BYTES };
}

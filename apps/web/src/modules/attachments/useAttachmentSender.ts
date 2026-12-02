import { useCallback, useState } from "react";
import {
  ATTACHMENT_CHUNK_SIZE_BYTES,
  callClientWireProtobuf,
  ClientWireOp,
  generateMediaIdHex,
  type ClientDecryptedMessageItem,
} from "../../lib/protoWire";
import { formatMessageSummaryLabel } from "../messaging/chatFormatters";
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
  onOptimisticAppend: (
    peer: string,
    item: ClientDecryptedMessageItem,
    summaryLabel: string,
    nowMs: number,
  ) => void;
  onDiscardOptimistic: (messageIdShort: string) => void;
  onReloadPeerHistory: (peer: string) => void;
  onError: (message: string) => void;
}

export function useAttachmentSender({
  activeUsername,
  selectedPeer,
  replyingToMessage,
  onClearReplying,
  onOptimisticAppend,
  onDiscardOptimistic,
  onReloadPeerHistory,
  onError,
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
      const nowMs = Date.now();
      const optimisticId = `opt-${nowMs}`;
      const file = att.file;
      const isPhoto = att.kind === "photo";
      const mimeType = file.type || "application/octet-stream";
      const totalChunks = countAttachmentChunks(file.size);
      const text = caption.trim();

      const reply = replyingToMessage;
      const replyIdShort = reply?.message_id_short ?? "";
      const replySender = reply?.sender_username ?? "";
      const replyText = reply ? formatMessageSummaryLabel(reply) : "";
      onClearReplying();

      registerLocalAttachmentBlob(mediaId, file);
      const optimistic: ClientDecryptedMessageItem = {
        sender_username: activeUsername,
        ratchet_step: nowMs,
        message_id_short: optimisticId,
        timestamp_ms: nowMs,
        is_read_by_peer: false,
        decrypted_text: text,
        wire_bytes_len: file.size,
        nonce_hex: "",
        ciphertext_hex: "",
        signature_hex_short: "",
        reply_to_message_id_short: replyIdShort,
        reply_to_sender: replySender,
        reply_to_text: replyText,
        is_edited: false,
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
      onOptimisticAppend(peer, optimistic, formatMessageSummaryLabel(optimistic), nowMs);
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
          reply_to_message_id_short: replyIdShort,
          reply_to_sender: replySender,
          reply_to_text: replyText,
          attachment_media_id: mediaId,
          attachment_kind: att.kind,
          attachment_file_name: file.name,
          attachment_mime_type: mimeType,
          attachment_total_bytes: file.size,
          attachment_total_chunks: totalChunks,
          attachment_width: isPhoto ? att.width : 0,
          attachment_height: isPhoto ? att.height : 0,
          attachment_thumb_jpeg: isPhoto ? att.thumbJpeg : undefined,
        });
        if (!resp.ok) {
          throw new Error(resp.error_message || "Не удалось отправить файл");
        }
        onReloadPeerHistory(peer);
      } catch (err) {
        onDiscardOptimistic(optimisticId);
        void discardAttachmentUpload(activeUsername, mediaId);
        onError(err instanceof Error ? err.message : "Не удалось отправить файл");
      } finally {
        setProgressFor(mediaId, null);
      }
    },
    [
      activeUsername,
      selectedPeer,
      replyingToMessage,
      onClearReplying,
      onOptimisticAppend,
      onDiscardOptimistic,
      onReloadPeerHistory,
      onError,
      setProgressFor,
    ],
  );

  return { uploadProgress, sendAttachment, chunkSizeBytes: ATTACHMENT_CHUNK_SIZE_BYTES };
}

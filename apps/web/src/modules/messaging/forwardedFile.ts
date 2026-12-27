import type { MessageContent } from "../../lib/chatApi";
import { newMediaSecret } from "../../lib/e2ee/media";
import type { ClientDecryptedMessageItem } from "../../lib/protoWire";
import { downloadAttachment, showCopyFrom } from "../attachments/attachmentTransfer";
import { prepareDocument } from "../attachments/attachmentUtils";
import { describeFile, type FileMessage } from "../attachments/useAttachmentSender";
import { downloadVoice } from "../voice/voiceDownload";

/** Скачивание и загрузка занимают примерно поровну. */
const DOWNLOAD_SHARE = 0.5;

export interface ForwardedFile extends Omit<FileMessage, "peer" | "pending"> {
  /** Что показать в ленте, пока файл пересылается. */
  preview: MessageContent;
}

/** Имя нужно только очистке: по нему она узнаёт вид файла. */
const asFile = (blob: Blob, name: string) => new File([blob], name, { type: blob.type });

function forwardedVoice(
  fromPeer: string,
  message: ClientDecryptedMessageItem,
  text: MessageContent,
): ForwardedFile {
  const media = newMediaSecret();
  const preview: MessageContent = {
    ...text,
    voice_media_id: media.mediaId,
    voice_media_key: media.mediaKey,
    voice_duration_ms: message.voice_duration_ms,
    voice_mime_type: message.voice_mime_type,
    voice_total_chunks: message.voice_total_chunks,
    voice_total_bytes: message.voice_total_bytes,
    voice_waveform: message.voice_waveform,
  };
  return {
    media,
    preview,
    prepareShare: DOWNLOAD_SHARE,
    prepare: async (onProgress) => {
      const file = await prepareDocument(
        asFile(await downloadVoice(fromPeer, message, onProgress), "voice"),
      );
      const size = describeFile(file);
      return {
        file,
        content: {
          ...preview,
          voice_total_chunks: size.attachment_total_chunks,
          voice_total_bytes: size.attachment_total_bytes,
        },
      };
    },
  };
}

function forwardedAttachment(
  fromPeer: string,
  message: ClientDecryptedMessageItem,
  text: MessageContent,
): ForwardedFile {
  const media = newMediaSecret();
  const preview: MessageContent = {
    ...text,
    attachment_media_id: media.mediaId,
    attachment_media_key: media.mediaKey,
    attachment_kind: message.attachment_kind,
    attachment_file_name: message.attachment_file_name,
    attachment_mime_type: message.attachment_mime_type,
    attachment_total_bytes: message.attachment_total_bytes,
    attachment_total_chunks: message.attachment_total_chunks,
    attachment_width: message.attachment_width,
    attachment_height: message.attachment_height,
    attachment_duration_ms: message.attachment_duration_ms,
    attachment_thumb_jpeg: message.attachment_thumb_jpeg,
  };
  const original = downloadAttachment(fromPeer, message);
  showCopyFrom(message.attachment_media_id ?? "", media.mediaId, original);
  return {
    media,
    preview,
    prepareShare: DOWNLOAD_SHARE,
    prepare: async () => {
      const { blob } = await original;
      const file = await prepareDocument(asFile(blob, message.attachment_file_name || "file"));
      return { file, content: { ...preview, ...describeFile(file) } };
    },
  };
}

/**
 * Копия файла или голосового для другого чата. Она зашифрована новым ключом и лежит на сервере
 * отдельно: сервер не видит, что файл тот же, а удаление исходного сообщения её не заденет.
 */
export function forwardedFile(
  fromPeer: string,
  message: ClientDecryptedMessageItem,
  text: MessageContent,
): ForwardedFile | null {
  if (message.voice_media_id) return forwardedVoice(fromPeer, message, text);
  if (message.attachment_media_id) return forwardedAttachment(fromPeer, message, text);
  return null;
}

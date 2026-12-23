import { downloadMedia } from "../../lib/e2ee/media";
import type { ClientDecryptedMessageItem } from "../../lib/protoWire";

/** Скачивает и расшифровывает голосовое целиком. */
export async function downloadVoice(
  peer: string,
  msg: ClientDecryptedMessageItem,
  onProgress: (ratio: number) => void,
): Promise<Blob> {
  const parts = await downloadMedia(
    {
      peer,
      messageId: msg.message_id,
      mediaId: msg.voice_media_id ?? "",
      mediaKey: msg.voice_media_key ?? new Uint8Array(0),
      totalChunks: msg.voice_total_chunks ?? 0,
      totalBytes: msg.voice_total_bytes ?? 0,
    },
    onProgress,
  );
  return new Blob(parts as BlobPart[], { type: msg.voice_mime_type || "audio/webm" });
}

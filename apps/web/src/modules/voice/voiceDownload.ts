import {
  callClientWireProtobuf,
  ClientWireOp,
  type ClientDecryptedMessageItem,
} from "../../lib/protoWire";

const BATCH_CHUNKS = 8;

/** Скачивает голосовое целиком. Если части не хватает, бросает ошибку, а не отдает обрывок. */
export async function downloadVoice(
  caller: string,
  peer: string,
  msg: ClientDecryptedMessageItem,
  onProgress: (ratio: number) => void,
): Promise<Blob> {
  const expected = Math.max(1, msg.voice_total_chunks ?? 1);
  const chunks: Uint8Array[] = [];
  while (chunks.length < expected) {
    const resp = await callClientWireProtobuf({
      op: ClientWireOp.FetchVoiceChunks,
      caller_username: caller,
      peer_username: peer,
      voice_media_id: msg.voice_media_id,
      voice_chunk_index: chunks.length,
      limit: BATCH_CHUNKS,
    });
    if (!resp.ok) throw new Error(resp.error_message);
    if (resp.voice_chunks.length === 0) throw new Error("Голосовое сообщение неполное");
    chunks.push(...resp.voice_chunks);
    onProgress(Math.min(1, chunks.length / expected));
  }
  return new Blob(chunks as BlobPart[], { type: msg.voice_mime_type || "audio/webm" });
}

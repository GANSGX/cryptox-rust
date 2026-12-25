import { fromHex, toHex } from "../bytes";
import { ClientError } from "../errors";
import { ClientWireOp } from "../protoWire";
import { currentSession } from "./secureSession";

/**
 * Размер части файла до шифрования. Вместе со служебными данными она занимает на диске сервера
 * одну страницу: 128 и 32 КБ. Ровно столько брать нельзя, понадобилась бы вдвое большая.
 */
export const ATTACHMENT_CHUNK_SIZE_BYTES = 130_000;
export const VOICE_CHUNK_SIZE_BYTES = 32_000;
/** Максимальный размер одного вложения (50 МБ). */
export const ATTACHMENT_MAX_BYTES = 50 * 1024 * 1024;

const DOWNLOAD_BATCH_CHUNKS = 16;

/** Файл со своим ключом. Ключ получает только собеседник, внутри сообщения. */
export interface MediaSecret {
  mediaId: string;
  mediaKey: Uint8Array;
}

export function newMediaSecret(): MediaSecret {
  return {
    mediaId: toHex(crypto.getRandomValues(new Uint8Array(16))),
    mediaKey: currentSession().crypto.new_media_key(),
  };
}

/** Шифрует и загружает часть файла. При обрыве связи повторяет ту же часть. */
export async function uploadMediaChunk(
  { mediaId, mediaKey }: MediaSecret,
  index: number,
  data: Uint8Array,
): Promise<void> {
  const session = currentSession();
  await session.callReliably({
    op: ClientWireOp.UploadMediaChunk,
    media_id: mediaId,
    chunk_index: index,
    chunk_data: session.crypto.seal_media_chunk(mediaKey, fromHex(mediaId), index, data),
  });
}

/** Ответ не важен: брошенные части сервер со временем удалит сам. */
export function discardMedia(mediaId: string): void {
  currentSession()
    .call({ op: ClientWireOp.DiscardMediaUpload, media_id: mediaId })
    .catch(() => undefined);
}

export interface MediaSource extends MediaSecret {
  peer: string;
  /** Сообщение, к которому приложен файл. */
  messageId: string;
  totalChunks: number;
  totalBytes: number;
}

/** Скачивает файл целиком. Если часть пропала или изменена, бросает ошибку, а не обрывок. */
export async function downloadMedia(
  source: MediaSource,
  onProgress: (ratio: number) => void,
): Promise<Uint8Array[]> {
  const session = currentSession();
  const rawId = fromHex(source.mediaId);
  const parts: Uint8Array[] = [];
  while (parts.length < source.totalChunks) {
    const resp = await session.callReliably({
      op: ClientWireOp.FetchMediaChunks,
      peer_username: source.peer,
      target_message_id: source.messageId,
      media_id: source.mediaId,
      chunk_index: parts.length,
      limit: Math.min(DOWNLOAD_BATCH_CHUNKS, source.totalChunks - parts.length),
    });
    if (resp.media_chunks.length === 0) throw new ClientError("Файл на сервере неполный");
    for (const sealed of resp.media_chunks) {
      const index = parts.length;
      parts.push(session.crypto.open_media_chunk(source.mediaKey, rawId, index, sealed));
    }
    onProgress(Math.min(1, parts.length / source.totalChunks));
  }
  const size = parts.reduce((sum, part) => sum + part.length, 0);
  if (size !== source.totalBytes) throw new ClientError("Файл поврежден");
  return parts;
}

import {
  ATTACHMENT_CHUNK_SIZE_BYTES,
  callClientWireProtobuf,
  ClientWireOp,
} from "../../lib/protoWire";

const UPLOAD_CONCURRENCY = 4;
const DOWNLOAD_BATCH_CHUNKS = 16;

const blobUrlCache = new Map<string, string>();
const inflightDownloads = new Map<string, Promise<string>>();
const progressListeners = new Map<string, Set<(ratio: number) => void>>();

export function getCachedAttachmentUrl(mediaId: string): string | undefined {
  return blobUrlCache.get(mediaId);
}

/** Регистрирует локальный файл отправителя, чтобы фото показывалось мгновенно без повторного скачивания. */
export function registerLocalAttachmentBlob(mediaId: string, blob: Blob): string {
  const existing = blobUrlCache.get(mediaId);
  if (existing) return existing;
  const url = URL.createObjectURL(blob);
  blobUrlCache.set(mediaId, url);
  return url;
}

export function subscribeAttachmentProgress(
  mediaId: string,
  listener: (ratio: number) => void,
): () => void {
  let set = progressListeners.get(mediaId);
  if (!set) {
    set = new Set();
    progressListeners.set(mediaId, set);
  }
  set.add(listener);
  return () => {
    set.delete(listener);
    if (set.size === 0) progressListeners.delete(mediaId);
  };
}

function notifyProgress(mediaId: string, ratio: number): void {
  progressListeners.get(mediaId)?.forEach((fn) => fn(ratio));
}

export interface DownloadAttachmentParams {
  activeUsername: string;
  peerUsername: string;
  mediaId: string;
  mimeType: string;
  totalChunks: number;
}

async function fetchAllChunks(p: DownloadAttachmentParams): Promise<Uint8Array[]> {
  const parts: Uint8Array[] = [];
  let index = 0;
  while (index < p.totalChunks) {
    const resp = await callClientWireProtobuf({
      op: ClientWireOp.FetchVoiceChunks,
      caller_username: p.activeUsername,
      peer_username: p.peerUsername,
      attachment_media_id: p.mediaId,
      voice_chunk_index: index,
      limit: DOWNLOAD_BATCH_CHUNKS,
    });
    if (!resp.ok || resp.voice_chunks.length === 0) {
      throw new Error(resp.error_message || "Не удалось загрузить файл");
    }
    parts.push(...resp.voice_chunks);
    index += resp.voice_chunks.length;
    notifyProgress(p.mediaId, Math.min(1, index / p.totalChunks));
  }
  return parts;
}

/** Скачивает и расшифровывает все E2EE-чанки вложения, собирает `Blob` и кэширует `blob:` URL. */
export function downloadAttachmentBlobUrl(
  p: DownloadAttachmentParams,
): Promise<string> {
  const cached = blobUrlCache.get(p.mediaId);
  if (cached) return Promise.resolve(cached);
  const running = inflightDownloads.get(p.mediaId);
  if (running) return running;

  const task = fetchAllChunks(p)
    .then((parts) => {
      const blob = new Blob(parts as BlobPart[], {
        type: p.mimeType || "application/octet-stream",
      });
      return registerLocalAttachmentBlob(p.mediaId, blob);
    })
    .finally(() => {
      inflightDownloads.delete(p.mediaId);
    });
  inflightDownloads.set(p.mediaId, task);
  return task;
}

export interface UploadAttachmentParams {
  file: File;
  mediaId: string;
  activeUsername: string;
  peerUsername: string;
  onProgress: (ratio: number) => void;
}

export function countAttachmentChunks(sizeBytes: number): number {
  return Math.max(1, Math.ceil(sizeBytes / ATTACHMENT_CHUNK_SIZE_BYTES));
}

async function uploadOneChunk(p: UploadAttachmentParams, index: number, total: number) {
  const start = index * ATTACHMENT_CHUNK_SIZE_BYTES;
  const end = Math.min(p.file.size, start + ATTACHMENT_CHUNK_SIZE_BYTES);
  const data = new Uint8Array(await p.file.slice(start, end).arrayBuffer());
  const resp = await callClientWireProtobuf({
    op: ClientWireOp.UploadVoiceChunk,
    caller_username: p.activeUsername,
    peer_username: p.peerUsername,
    attachment_media_id: p.mediaId,
    voice_chunk_index: index,
    voice_total_chunks: total,
    voice_chunk_data: data,
  });
  if (!resp.ok) {
    throw new Error(resp.error_message || "Ошибка загрузки части файла");
  }
}

/** Чанковая загрузка: первый чанк устанавливает E2EE-сессию, остальные уходят пулом из 4 параллельных запросов. */
export async function uploadAttachmentFile(p: UploadAttachmentParams): Promise<number> {
  const total = countAttachmentChunks(p.file.size);
  let done = 0;
  const bump = () => {
    done += 1;
    p.onProgress(done / total);
  };

  await uploadOneChunk(p, 0, total);
  bump();

  let next = 1;
  const worker = async () => {
    while (next < total) {
      const index = next;
      next += 1;
      await uploadOneChunk(p, index, total);
      bump();
    }
  };
  await Promise.all(
    Array.from({ length: Math.min(UPLOAD_CONCURRENCY, Math.max(0, total - 1)) }, worker),
  );
  return total;
}

export async function discardAttachmentUpload(
  activeUsername: string,
  mediaId: string,
): Promise<void> {
  try {
    await callClientWireProtobuf({
      op: ClientWireOp.DiscardVoiceUpload,
      caller_username: activeUsername,
      attachment_media_id: mediaId,
    });
  } catch {
    // Сервер сам вычистит осиротевшие чанки при удалении сообщения
  }
}

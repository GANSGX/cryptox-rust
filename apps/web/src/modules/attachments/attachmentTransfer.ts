import {
  ATTACHMENT_CHUNK_SIZE_BYTES,
  downloadMedia,
  uploadMediaChunk,
  type MediaSecret,
  type MediaSource,
} from "../../lib/e2ee/media";
import { ClientError } from "../../lib/errors";
import { safePhotoType } from "./imageSize";

const UPLOAD_CONCURRENCY = 4;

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

/** Фото показывается сразу, поэтому сначала проверяется, что его безопасно распаковать. */
async function photoBlob(parts: BlobPart[]): Promise<Blob> {
  const bytes = new Uint8Array(await new Blob(parts).arrayBuffer());
  const type = safePhotoType(bytes);
  if (!type) throw new ClientError("Фото повреждено или слишком большое");
  return new Blob([bytes], { type });
}

/** Скачивает и расшифровывает вложение и запоминает его адрес `blob:`. */
export function downloadAttachmentBlobUrl(
  source: MediaSource,
  kind: string | undefined,
  mimeType: string,
): Promise<string> {
  const { mediaId } = source;
  const cached = blobUrlCache.get(mediaId);
  if (cached) return Promise.resolve(cached);
  const running = inflightDownloads.get(mediaId);
  if (running) return running;

  const task = downloadMedia(source, (ratio) => notifyProgress(mediaId, ratio))
    .then((parts) => {
      const data = parts as BlobPart[];
      return kind === "photo" ? photoBlob(data) : new Blob(data, { type: mimeType });
    })
    .then((blob) => registerLocalAttachmentBlob(mediaId, blob))
    .finally(() => {
      inflightDownloads.delete(mediaId);
    });
  inflightDownloads.set(mediaId, task);
  return task;
}

export function countAttachmentChunks(sizeBytes: number): number {
  return Math.max(1, Math.ceil(sizeBytes / ATTACHMENT_CHUNK_SIZE_BYTES));
}

/** Шифрует и загружает файл частями, по четыре одновременно. */
export async function uploadAttachmentFile(
  file: File,
  media: MediaSecret,
  onProgress: (ratio: number) => void,
): Promise<void> {
  const total = countAttachmentChunks(file.size);
  let done = 0;
  let next = 0;
  let hasFailed = false;
  const worker = async () => {
    while (next < total && !hasFailed) {
      const index = next;
      next += 1;
      const start = index * ATTACHMENT_CHUNK_SIZE_BYTES;
      const part = file.slice(start, start + ATTACHMENT_CHUNK_SIZE_BYTES);
      try {
        await uploadMediaChunk(media, index, new Uint8Array(await part.arrayBuffer()));
      } catch (err) {
        hasFailed = true;
        throw err;
      }
      done += 1;
      onProgress(done / total);
    }
  };
  await Promise.all(Array.from({ length: Math.min(UPLOAD_CONCURRENCY, total) }, worker));
}

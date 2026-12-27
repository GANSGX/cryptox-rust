import {
  ATTACHMENT_CHUNK_SIZE_BYTES,
  downloadMedia,
  uploadMediaChunk,
  type MediaSecret,
  type MediaSource,
} from "../../lib/e2ee/media";
import { ClientError } from "../../lib/errors";
import type { ClientDecryptedMessageItem } from "../../lib/protoWire";
import { safePhotoType } from "./imageSize";

const UPLOAD_CONCURRENCY = 4;

interface LocalFile {
  url: string;
  blob: Blob;
}

/** Файлы, которые уже есть на устройстве. Ключ: номер вложения. */
const localFiles = new Map<string, LocalFile>();
const inflightDownloads = new Map<string, Promise<LocalFile>>();
const progressListeners = new Map<string, Set<(ratio: number) => void>>();

export function getCachedAttachmentUrl(mediaId: string): string | undefined {
  return localFiles.get(mediaId)?.url;
}

/** Регистрирует локальный файл отправителя, чтобы фото показывалось мгновенно без повторного скачивания. */
export function registerLocalAttachmentBlob(mediaId: string, blob: Blob): LocalFile {
  const existing = localFiles.get(mediaId);
  if (existing) return existing;
  const file = { url: URL.createObjectURL(blob), blob };
  localFiles.set(mediaId, file);
  return file;
}

/** Собеседнику ушёл уже подготовленный файл. Переслать дальше надо его, а не исходный. */
export function noteSentFile(mediaId: string, blob: Blob): void {
  const shown = localFiles.get(mediaId);
  if (shown) localFiles.set(mediaId, { ...shown, blob });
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

function sourceOf(peer: string, message: ClientDecryptedMessageItem): MediaSource {
  return {
    peer,
    messageId: message.message_id,
    mediaId: message.attachment_media_id ?? "",
    mediaKey: message.attachment_media_key ?? new Uint8Array(0),
    totalChunks: message.attachment_total_chunks ?? 0,
    totalBytes: message.attachment_total_bytes ?? 0,
  };
}

/** Скачивает и расшифровывает вложение из чата с `peer`. Второй раз оно не скачивается. */
export function downloadAttachment(
  peer: string,
  message: ClientDecryptedMessageItem,
): Promise<LocalFile> {
  const source = sourceOf(peer, message);
  const { mediaId } = source;
  const cached = localFiles.get(mediaId);
  if (cached) return Promise.resolve(cached);
  const running = inflightDownloads.get(mediaId);
  if (running) return running;

  const task = downloadMedia(source, (ratio) => notifyProgress(mediaId, ratio))
    .then((parts) => {
      const data = parts as BlobPart[];
      return message.attachment_kind === "photo"
        ? photoBlob(data)
        : new Blob(data, { type: message.attachment_mime_type });
    })
    .then((blob) => registerLocalAttachmentBlob(mediaId, blob))
    .finally(() => {
      inflightDownloads.delete(mediaId);
    });
  inflightDownloads.set(mediaId, task);
  return task;
}

/**
 * Пересланное вложение показывается из того же файла, что и исходное: на сервере его под новым
 * номером ещё нет.
 */
export function showCopyFrom(originalId: string, copyId: string, original: Promise<LocalFile>): void {
  const ready = localFiles.get(originalId);
  if (ready) {
    registerLocalAttachmentBlob(copyId, ready.blob);
    return;
  }
  const copying = original
    .then(({ blob }) => registerLocalAttachmentBlob(copyId, blob))
    .finally(() => inflightDownloads.delete(copyId));
  inflightDownloads.set(copyId, copying);
  // О неудаче скажет сама пересылка
  copying.catch(() => undefined);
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

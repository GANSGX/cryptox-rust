import { ATTACHMENT_MAX_BYTES } from "../../lib/e2ee/media";
import { ClientError } from "../../lib/errors";
import type { AttachmentKind } from "../../lib/protoWire";
import { cleanHeic } from "./heicMetadata";
import { cleanImage } from "./imageMetadata";
import { inspectPhoto, preparePhoto, type PreparedMedia } from "./photoPrep";
import { cleanUnplayableVideo, inspectVideo, isAnimation, prepareVideo } from "./videoPrep";

export interface PendingAttachment {
  id: string;
  file: File;
  /** Выбранный способ отправки: фото и видео обрабатываются, файл уходит как есть. */
  kind: AttachmentKind;
  /** Чем файл станет, если отправить его не как документ. `null`: только документ. */
  mediaKind: AttachmentKind | null;
  previewUrl: string | null;
  width: number;
  height: number;
  durationMs: number;
  thumbJpeg: Uint8Array;
}

/** То, что видно о фото или видео до отправки. */
type MediaPreview = Pick<
  PendingAttachment,
  "mediaKind" | "width" | "height" | "durationMs" | "thumbJpeg"
>;

export type StageResult =
  | { ok: true; item: PendingAttachment }
  | { ok: false; reason: string };

const NO_PREVIEW: MediaPreview = {
  mediaKind: null,
  width: 0,
  height: 0,
  durationMs: 0,
  thumbJpeg: new Uint8Array(0),
};

export function isPhotoFile(file: File): boolean {
  return file.type.startsWith("image/") && file.type !== "image/svg+xml";
}

/** Система не всегда сообщает тип файла, тогда выручает расширение. */
function isVideoFile(file: File): boolean {
  return file.type.startsWith("video/") || /\.(mp4|m4v|mov|3gp|webm|mkv)$/i.test(file.name);
}

function isHeicFile(file: File): boolean {
  return /^image\/hei[cf]/.test(file.type) || /\.hei[cf]$/i.test(file.name);
}

export function formatFileSize(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${Math.max(1, Math.round(bytes / 1024))} KB`;
  const mb = bytes / (1024 * 1024);
  if (mb < 10) return `${mb.toFixed(1)} MB`;
  if (mb < 1024) return `${Math.round(mb)} MB`;
  return `${(mb / 1024).toFixed(1)} GB`;
}

export function getFileExtension(name: string): string {
  const dot = name.lastIndexOf(".");
  if (dot <= 0 || dot === name.length - 1) return "";
  return name.slice(dot + 1).toUpperCase();
}

/** Разбирает фото или видео. Если браузер с ним не справился, файл уйдет документом. */
async function previewMedia(file: File): Promise<MediaPreview | "too_long"> {
  if (isPhotoFile(file)) {
    const photo = await inspectPhoto(file);
    return photo ? { ...NO_PREVIEW, ...photo, mediaKind: "photo" } : NO_PREVIEW;
  }
  if (!isVideoFile(file)) return NO_PREVIEW;
  const check = await inspectVideo(file);
  if (check.status === "too_long") return "too_long";
  if (check.status === "unsupported") return NO_PREVIEW;
  const { width, height, durationMs, posterJpeg } = check.info;
  const mediaKind = isAnimation(check.info, file.size) ? "animation" : "video";
  return { mediaKind, width, height, durationMs, thumbJpeg: posterJpeg };
}

/**
 * Убирает скрытые данные из фото и видео, которые браузер не умеет показывать. Обычный файл
 * отдаёт как есть. `null`: это фото или видео, но разобрать его не удалось.
 */
async function cleanUnviewable(file: File): Promise<File | null> {
  if (isVideoFile(file)) return cleanUnplayableVideo(file);
  if (!isPhotoFile(file) && !isHeicFile(file)) return file;
  const bytes = new Uint8Array(await file.arrayBuffer());
  const clean = cleanImage(bytes)?.bytes ?? cleanHeic(bytes);
  return clean && new File([clean as BlobPart], file.name, { type: file.type });
}

export async function stageAttachmentFile(
  file: File,
  forceDocument: boolean,
): Promise<StageResult> {
  if (file.size === 0) {
    return { ok: false, reason: `Файл «${file.name}» пустой` };
  }
  const tooLarge: StageResult = { ok: false, reason: `Файл «${file.name}» больше 50 МБ` };
  const isTooLarge = file.size > ATTACHMENT_MAX_BYTES;
  if (isTooLarge && forceDocument) return tooLarge;

  const preview = await previewMedia(file);
  if (preview === "too_long") return tooLarge;
  // Большое видео уменьшится перед отправкой, остальное ушло бы как есть
  const willShrink = preview.mediaKind === "video";
  if (isTooLarge && !willShrink) return tooLarge;

  const { mediaKind } = preview;
  const kind = forceDocument || !mediaKind ? "document" : mediaKind;
  // Человек отправлял фото или видео, а файлом оно стало только из-за возможностей браузера
  const ready = forceDocument || mediaKind ? file : await cleanUnviewable(file);
  if (!ready) {
    return {
      ok: false,
      reason: `В «${file.name}» могут остаться скрытые данные. Отправьте через «Документ»`,
    };
  }
  const id = `att-${Date.now()}-${Math.random().toString(36).slice(2, 8)}`;
  const previewUrl = mediaKind ? URL.createObjectURL(file) : null;
  return { ok: true, item: { ...preview, id, file: ready, kind, previewUrl } };
}

/** Готовит файл к отправке. То, что человек сам отправил файлом, уходит без изменений. */
export async function prepareAttachment(
  att: PendingAttachment,
  onProgress: (ratio: number) => void,
): Promise<PreparedMedia> {
  if (att.kind === "photo") return preparePhoto(att.file);
  if (att.kind === "video" || att.kind === "animation") return prepareVideo(att.file, onProgress);
  if (att.file.size > ATTACHMENT_MAX_BYTES) {
    throw new ClientError(`Файл «${att.file.name}» больше 50 МБ`);
  }
  return { file: att.file, width: 0, height: 0 };
}

/** Длительность вида «1:05». */
export function formatDuration(ms: number): string {
  const total = Math.max(0, Math.round(ms / 1000));
  return `${Math.floor(total / 60)}:${String(total % 60).padStart(2, "0")}`;
}

export function computePhotoDisplaySize(
  width: number,
  height: number,
): { w: number; h: number } {
  const MAX_W = 340;
  const MAX_H = 420;
  const MIN_SIDE = 96;
  if (!width || !height) return { w: 280, h: 210 };
  let dw = Math.min(MAX_W, width);
  let dh = (dw * height) / width;
  if (dh > MAX_H) {
    dh = MAX_H;
    dw = (dh * width) / height;
  }
  return {
    w: Math.round(Math.max(MIN_SIDE, dw)),
    h: Math.round(Math.max(MIN_SIDE, dh)),
  };
}

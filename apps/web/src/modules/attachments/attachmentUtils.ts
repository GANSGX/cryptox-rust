import { ATTACHMENT_MAX_BYTES } from "../../lib/e2ee/media";
import type { AttachmentKind } from "../../lib/protoWire";

export interface PendingAttachment {
  id: string;
  file: File;
  /** Выбранный способ отправки: «Фото» (со сжатым превью) или «Файл» (как есть). */
  kind: AttachmentKind;
  /** `true`, если файл — растровое изображение и его можно отправить как фото. */
  isImage: boolean;
  previewUrl: string | null;
  width: number;
  height: number;
  thumbJpeg: Uint8Array;
}

export type StageResult =
  | { ok: true; item: PendingAttachment }
  | { ok: false; reason: string };

const THUMB_MAX_SIDE = 40;
const EMPTY_BYTES = new Uint8Array(0);

export function isPhotoFile(file: File): boolean {
  return file.type.startsWith("image/") && file.type !== "image/svg+xml";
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

async function renderThumbJpeg(bitmap: ImageBitmap): Promise<Uint8Array> {
  const scale = Math.min(1, THUMB_MAX_SIDE / Math.max(bitmap.width, bitmap.height));
  const w = Math.max(1, Math.round(bitmap.width * scale));
  const h = Math.max(1, Math.round(bitmap.height * scale));
  const canvas = document.createElement("canvas");
  canvas.width = w;
  canvas.height = h;
  const ctx = canvas.getContext("2d");
  if (!ctx) return EMPTY_BYTES;
  ctx.drawImage(bitmap, 0, 0, w, h);
  const blob = await new Promise<Blob | null>((resolve) =>
    canvas.toBlob(resolve, "image/jpeg", 0.55),
  );
  if (!blob) return EMPTY_BYTES;
  return new Uint8Array(await blob.arrayBuffer());
}

async function analyzeImage(
  file: File,
): Promise<{ width: number; height: number; thumb: Uint8Array }> {
  try {
    const bitmap = await createImageBitmap(file);
    const thumb = await renderThumbJpeg(bitmap);
    const result = { width: bitmap.width, height: bitmap.height, thumb };
    bitmap.close();
    return result;
  } catch {
    return { width: 0, height: 0, thumb: EMPTY_BYTES };
  }
}

export async function stageAttachmentFile(
  file: File,
  forceDocument: boolean,
): Promise<StageResult> {
  if (file.size === 0) {
    return { ok: false, reason: `Файл «${file.name}» пустой` };
  }
  if (file.size > ATTACHMENT_MAX_BYTES) {
    return { ok: false, reason: `Файл «${file.name}» больше 50 МБ` };
  }

  const id = `att-${Date.now()}-${Math.random().toString(36).slice(2, 8)}`;
  const isImage = isPhotoFile(file);
  if (!isImage) {
    return {
      ok: true,
      item: {
        id,
        file,
        kind: "document",
        isImage: false,
        previewUrl: null,
        width: 0,
        height: 0,
        thumbJpeg: EMPTY_BYTES,
      },
    };
  }

  const meta = await analyzeImage(file);
  return {
    ok: true,
    item: {
      id,
      file,
      kind: forceDocument ? "document" : "photo",
      isImage: true,
      previewUrl: URL.createObjectURL(file),
      width: meta.width,
      height: meta.height,
      thumbJpeg: meta.thumb,
    },
  };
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

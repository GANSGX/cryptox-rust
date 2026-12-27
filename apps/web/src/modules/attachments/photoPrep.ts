import { ClientError } from "../../lib/errors";
import { cleanImage } from "./cleaning/imageMetadata";

/** Длинная сторона фото после сжатия. Этого хватает на весь экран. */
const PHOTO_MAX_SIDE = 2560;
const PHOTO_QUALITY = 0.87;
/** Снимки экрана до этого размера уходят без сжатия, чтобы текст остался четким. */
const SHARP_PNG_MAX_BYTES = 1024 * 1024;
const BLURRED_THUMB_SIDE = 40;

export interface PreparedMedia {
  file: File;
  width: number;
  height: number;
}

export interface PhotoInfo {
  width: number;
  height: number;
  thumbJpeg: Uint8Array;
}

/** Рисует картинку в JPEG, вписав её в квадрат со стороной `maxSide`. */
export async function renderJpeg(
  source: CanvasImageSource & { width: number; height: number },
  maxSide: number,
  quality: number,
): Promise<{ blob: Blob; width: number; height: number }> {
  const scale = Math.min(1, maxSide / Math.max(source.width, source.height));
  const canvas = document.createElement("canvas");
  canvas.width = Math.max(1, Math.round(source.width * scale));
  canvas.height = Math.max(1, Math.round(source.height * scale));
  const ctx = canvas.getContext("2d");
  if (!ctx) throw new ClientError("Не удалось обработать изображение");
  // В JPEG нет прозрачности, без фона она стала бы черной
  ctx.fillStyle = "#fff";
  ctx.fillRect(0, 0, canvas.width, canvas.height);
  ctx.imageSmoothingQuality = "high";
  ctx.drawImage(source, 0, 0, canvas.width, canvas.height);
  const blob = await new Promise<Blob | null>((resolve) =>
    canvas.toBlob(resolve, "image/jpeg", quality),
  );
  if (!blob) throw new ClientError("Не удалось обработать изображение");
  return { blob, width: canvas.width, height: canvas.height };
}

/** Возвращает `null`, если браузер не умеет показывать такие картинки. */
export async function inspectPhoto(file: File): Promise<PhotoInfo | null> {
  try {
    const bitmap = await createImageBitmap(file);
    const { width, height } = bitmap;
    const thumb = await renderJpeg(bitmap, BLURRED_THUMB_SIDE, 0.55);
    bitmap.close();
    return { width, height, thumbJpeg: new Uint8Array(await thumb.blob.arrayBuffer()) };
  } catch {
    return null;
  }
}

/** Картинка без скрытых данных, которую не нужно сжимать: анимация или небольшой снимок экрана. */
async function keepPixels(file: File, longSide: number): Promise<File | null> {
  const clean = cleanImage(new Uint8Array(await file.arrayBuffer()));
  if (!clean) return null;
  const isSharpPng =
    file.type === "image/png" &&
    !clean.hadExif &&
    clean.bytes.length <= SHARP_PNG_MAX_BYTES &&
    longSide <= PHOTO_MAX_SIDE;
  if (!clean.isAnimated && !isSharpPng) return null;
  const extension = file.type.slice("image/".length);
  return new File([clean.bytes as BlobPart], `photo.${extension}`, { type: file.type });
}

async function sizeOf(image: Blob): Promise<{ width: number; height: number }> {
  const bitmap = await createImageBitmap(image);
  const { width, height } = bitmap;
  bitmap.close();
  return { width, height };
}

/** Сжимает фото и убирает из него скрытые данные, в том числе место съёмки. */
export async function preparePhoto(file: File): Promise<PreparedMedia> {
  const bitmap = await createImageBitmap(file);
  try {
    const kept = await keepPixels(file, Math.max(bitmap.width, bitmap.height));
    if (kept) return { file: kept, ...(await sizeOf(kept)) };
    const photo = await renderJpeg(bitmap, PHOTO_MAX_SIDE, PHOTO_QUALITY);
    return {
      file: new File([photo.blob], "photo.jpg", { type: "image/jpeg" }),
      width: photo.width,
      height: photo.height,
    };
  } finally {
    bitmap.close();
  }
}

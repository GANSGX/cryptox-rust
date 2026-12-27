/**
 * Вид и размер картинки по её началу, без распаковки. Картинку прислал собеседник: файл в
 * несколько килобайт может распаковаться в гигабайты и подвесить приложение.
 */

import { gifFrames } from "./cleaning/imageMetadata";

/** Отправитель сжимает фото до 2560 точек по длинной стороне, запас нужен гифкам. */
const MAX_PHOTO_PIXELS = 32_000_000;
/** Кадр для показа до загрузки не больше 320 точек по стороне. */
const MAX_THUMB_PIXELS = 1_000_000;

export interface ImageSize {
  type: "jpeg" | "png" | "gif" | "webp";
  width: number;
  height: number;
}

const ascii = (bytes: Uint8Array, start: number, length: number) =>
  String.fromCharCode(...bytes.subarray(start, start + length));

/** Размер JPEG лежит в разделе SOF, перед ним бывают другие. */
function jpegSize(view: DataView): ImageSize {
  let offset = 2;
  for (;;) {
    if (view.getUint8(offset) !== 0xff) throw new RangeError("Раздел JPEG");
    const marker = view.getUint8(offset + 1);
    // Между разделами допустимы лишние 0xff
    if (marker === 0xff) {
      offset += 1;
      continue;
    }
    // У этих разделов нет длины. В заголовке им не место: ими прячут настоящий размер
    if (marker <= 0x01 || (marker >= 0xd0 && marker <= 0xd9)) throw new RangeError("Раздел JPEG");
    const isFrame = marker >= 0xc0 && marker <= 0xcf && ![0xc4, 0xc8, 0xcc].includes(marker);
    if (isFrame) {
      return { type: "jpeg", height: view.getUint16(offset + 5), width: view.getUint16(offset + 7) };
    }
    const length = view.getUint16(offset + 2);
    if (length < 2) throw new RangeError("Размер раздела JPEG");
    offset += 2 + length;
  }
}

/** Кадр бывает больше самой гифки: браузер возьмёт больший размер. */
function gifSize(bytes: Uint8Array, view: DataView): ImageSize {
  const size: ImageSize = {
    type: "gif",
    width: view.getUint16(6, true),
    height: view.getUint16(8, true),
  };
  for (const frame of gifFrames(bytes)) {
    const side = (at: number) => view.getUint16(frame + at, true) + view.getUint16(frame + at + 4, true);
    size.width = Math.max(size.width, side(1));
    size.height = Math.max(size.height, side(3));
  }
  return size;
}

function webpSize(bytes: Uint8Array, view: DataView): ImageSize {
  const kind = ascii(bytes, 12, 4);
  if (kind === "VP8X") {
    const side = (offset: number) => 1 + view.getUint16(offset, true) + view.getUint8(offset + 2) * 65_536;
    return { type: "webp", width: side(24), height: side(27) };
  }
  if (kind === "VP8L") {
    const packed = view.getUint32(21, true);
    return { type: "webp", width: 1 + (packed & 0x3fff), height: 1 + ((packed >>> 14) & 0x3fff) };
  }
  if (kind !== "VP8 ") throw new RangeError("Вид WebP");
  return {
    type: "webp",
    width: view.getUint16(26, true) & 0x3fff,
    height: view.getUint16(28, true) & 0x3fff,
  };
}

/** `null`: это не картинка из тех, что отправляет приложение. */
export function readImageSize(bytes: Uint8Array): ImageSize | null {
  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  try {
    if (view.getUint16(0) === 0xffd8) return jpegSize(view);
    if (view.getUint32(0) === 0x89504e47 && ascii(bytes, 12, 4) === "IHDR") {
      return { type: "png", width: view.getUint32(16), height: view.getUint32(20) };
    }
    if (/^GIF8[79]a$/.test(ascii(bytes, 0, 6))) return gifSize(bytes, view);
    const isWebp = ascii(bytes, 0, 4) === "RIFF" && ascii(bytes, 8, 4) === "WEBP";
    return isWebp ? webpSize(bytes, view) : null;
  } catch {
    return null;
  }
}

function fits(size: ImageSize, maxPixels: number): boolean {
  return size.width * size.height <= maxPixels;
}

/** Тип фото собеседника или `null`, если показывать его опасно. */
export function safePhotoType(bytes: Uint8Array): string | null {
  const size = readImageSize(bytes);
  return size && fits(size, MAX_PHOTO_PIXELS) ? `image/${size.type}` : null;
}

export function isSafeThumb(bytes: Uint8Array): boolean {
  const size = readImageSize(bytes);
  return size?.type === "jpeg" && fits(size, MAX_THUMB_PIXELS);
}

/**
 * Убирает из картинки скрытые данные: место и время съёмки, модель камеры, подписи программ.
 * Сами пиксели не трогает, поэтому годится для анимаций и снимков экрана.
 */

const PNG_SIGNATURE = [0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a];
/** Без этих частей PNG и APNG не нарисовать или цвета изменятся. Остальное выбрасывается. */
const PNG_KEPT = new Set([
  "IHDR", "PLTE", "IDAT", "IEND", "tRNS", "acTL", "fcTL", "fdAT",
  "cHRM", "gAMA", "iCCP", "sBIT", "sRGB", "cICP", "pHYs",
]);
const WEBP_KEPT = new Set(["VP8 ", "VP8L", "VP8X", "ALPH", "ANIM", "ANMF", "ICCP"]);
const WEBP_ANIMATION_FLAG = 0x02;
/** Признаки EXIF и XMP в заголовке WebP. */
const WEBP_METADATA_FLAGS = 0x0c;
/** Эти расширения GIF хранят число повторов, остальные только чужие данные. */
const GIF_KEPT_APPS = new Set(["NETSCAPE2.0", "ANIMEXTS1.0"]);

export interface CleanImage {
  bytes: Uint8Array;
  isAnimated: boolean;
  /** Был ли EXIF. Вместе с ним пропадает и пометка о повороте снимка. */
  hadExif: boolean;
}

function ascii(bytes: Uint8Array, start: number, length: number): string {
  return String.fromCharCode(...bytes.subarray(start, start + length));
}

function viewOf(bytes: Uint8Array): DataView {
  return new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
}

function concat(parts: Uint8Array[]): Uint8Array {
  const out = new Uint8Array(parts.reduce((sum, part) => sum + part.length, 0));
  let offset = 0;
  for (const part of parts) {
    out.set(part, offset);
    offset += part.length;
  }
  return out;
}

function cleanPng(bytes: Uint8Array): CleanImage | null {
  const view = viewOf(bytes);
  const parts = [bytes.subarray(0, PNG_SIGNATURE.length)];
  let isAnimated = false;
  let hadExif = false;
  let offset = PNG_SIGNATURE.length;
  while (offset + 12 <= bytes.length) {
    const end = offset + 12 + view.getUint32(offset);
    if (end > bytes.length) return null;
    const type = ascii(bytes, offset + 4, 4);
    if (type === "acTL") isAnimated = true;
    if (type === "eXIf") hadExif = true;
    if (PNG_KEPT.has(type)) parts.push(bytes.subarray(offset, end));
    if (type === "IEND") return { bytes: concat(parts), isAnimated, hadExif };
    offset = end;
  }
  return null;
}

function cleanWebp(bytes: Uint8Array): CleanImage | null {
  const view = viewOf(bytes);
  const parts = [bytes.slice(0, 12)];
  let isAnimated = false;
  let hadExif = false;
  let offset = 12;
  while (offset + 8 <= bytes.length) {
    const size = view.getUint32(offset + 4, true);
    // Части выровнены до чётной длины
    const end = offset + 8 + size + (size % 2);
    if (offset + 8 + size > bytes.length) return null;
    const type = ascii(bytes, offset, 4);
    if (type === "EXIF") hadExif = true;
    if (WEBP_KEPT.has(type)) {
      const part = bytes.slice(offset, end);
      if (type === "VP8X" && size > 0) {
        isAnimated = ((part[8] ?? 0) & WEBP_ANIMATION_FLAG) !== 0;
        part[8] = (part[8] ?? 0) & ~WEBP_METADATA_FLAGS;
      }
      parts.push(part);
    }
    offset = end;
  }
  const out = concat(parts);
  viewOf(out).setUint32(4, out.length - 8, true);
  return { bytes: out, isAnimated, hadExif };
}

/** Размер таблицы цветов GIF по байту с признаками. */
function gifPaletteSize(flags: number): number {
  return flags & 0x80 ? 3 * 2 ** ((flags & 0x07) + 1) : 0;
}

/** Где кончается цепочка блоков GIF, или -1, если файл оборван. */
function gifBlocksEnd(bytes: Uint8Array, start: number): number {
  let offset = start;
  while (offset < bytes.length) {
    const size = bytes[offset] ?? 0;
    offset += 1 + size;
    if (size === 0) return offset;
  }
  return -1;
}

/** Нужны только задержка кадра и число повторов. Комментарии и прочее на картинке не видны. */
function isKeptGifExtension(bytes: Uint8Array, offset: number): boolean {
  const label = bytes[offset + 1];
  return label === 0xf9 || (label === 0xff && GIF_KEPT_APPS.has(ascii(bytes, offset + 3, 11)));
}

/** Где заканчивается блок GIF, который начинается с `offset`, или -1. */
function gifBlockEnd(bytes: Uint8Array, offset: number): number {
  if (bytes[offset] === 0x21) return gifBlocksEnd(bytes, offset + 2);
  if (bytes[offset] !== 0x2c) return -1;
  return gifBlocksEnd(bytes, offset + 11 + gifPaletteSize(bytes[offset + 9] ?? 0));
}

const gifHeaderEnd = (bytes: Uint8Array) => 13 + gifPaletteSize(bytes[10] ?? 0);

/** Где начинаются кадры GIF. */
export function* gifFrames(bytes: Uint8Array): Generator<number> {
  let offset = gifHeaderEnd(bytes);
  while (offset >= 0 && offset < bytes.length) {
    if (bytes[offset] === 0x2c) yield offset;
    offset = gifBlockEnd(bytes, offset);
  }
}

function cleanGif(bytes: Uint8Array): CleanImage | null {
  let offset = gifHeaderEnd(bytes);
  const parts = [bytes.subarray(0, offset)];
  let frames = 0;
  while (offset < bytes.length) {
    const kind = bytes[offset];
    if (kind === 0x3b) {
      parts.push(bytes.subarray(offset, offset + 1));
      return { bytes: concat(parts), isAnimated: frames > 1, hadExif: false };
    }
    const end = gifBlockEnd(bytes, offset);
    if (end < 0) return null;
    if (kind === 0x2c) frames += 1;
    if (kind === 0x2c || isKeptGifExtension(bytes, offset)) parts.push(bytes.subarray(offset, end));
    offset = end;
  }
  return null;
}

/** Возвращает `null`, если это не PNG, GIF или WebP либо файл поврежден. */
export function cleanImage(bytes: Uint8Array): CleanImage | null {
  if (PNG_SIGNATURE.every((byte, i) => bytes[i] === byte)) return cleanPng(bytes);
  if (ascii(bytes, 0, 4) === "RIFF" && ascii(bytes, 8, 4) === "WEBP") return cleanWebp(bytes);
  if (/^GIF8[79]a$/.test(ascii(bytes, 0, 6))) return cleanGif(bytes);
  return null;
}

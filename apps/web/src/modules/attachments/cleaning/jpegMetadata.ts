/**
 * Убирает из JPEG скрытые данные, не пережимая картинку. Остаются пиксели, цвета и поворот,
 * всё после конца картинки отбрасывается: там телефоны прячут ролик «живого» фото.
 */

const SOI = 0xd8;
const EOI = 0xd9;
const SOS = 0xda;
const APP0 = 0xe0;
const APP1 = 0xe1;
const APP2 = 0xe2;
const APP14 = 0xee;
const APP15 = 0xef;
const COMMENT = 0xfe;
const ORIENTATION = 0x0112;

const isAscii = (bytes: Uint8Array, text: string) =>
  [...text].every((char, i) => bytes[i] === char.charCodeAt(0));

/** Поворот снимка из EXIF: 1 означает, что поворачивать не нужно. */
function readOrientation(exif: Uint8Array): number {
  const tiff = exif.subarray(6);
  const view = new DataView(tiff.buffer, tiff.byteOffset, tiff.byteLength);
  try {
    const isLittle = view.getUint16(0) === 0x4949;
    const fields = view.getUint32(4, isLittle);
    const count = view.getUint16(fields, isLittle);
    for (let i = 0; i < count; i += 1) {
      const field = fields + 2 + i * 12;
      if (view.getUint16(field, isLittle) === ORIENTATION) {
        const value = view.getUint16(field + 8, isLittle);
        return value >= 1 && value <= 8 ? value : 1;
      }
    }
  } catch {
    // Повреждённый EXIF всё равно выбрасывается
  }
  return 1;
}

/** EXIF, в котором есть только поворот. */
function orientationSegment(orientation: number): Uint8Array {
  return Uint8Array.of(
    0xff, APP1, 0, 34,
    0x45, 0x78, 0x69, 0x66, 0, 0,
    0x4d, 0x4d, 0, 0x2a, 0, 0, 0, 8,
    0, 1,
    1, 0x12, 0, 3, 0, 0, 0, 1, 0, orientation, 0, 0,
    0, 0, 0, 0,
  );
}

/** Нужна ли часть, чтобы показать картинку. Возвращает её без лишнего. */
function keptSegment(marker: number, segment: Uint8Array): Uint8Array | null {
  const data = segment.subarray(4);
  if (marker === APP0) {
    if (!isAscii(data, "JFIF\0") || data.length < 14) return null;
    // После заголовка лежит уменьшенная копия, иногда ещё не обрезанного снимка
    const header = Uint8Array.from(segment.subarray(0, 18));
    header.set([0, 16], 2);
    header.set([0, 0], 16);
    return header;
  }
  if (marker === APP2) return isAscii(data, "ICC_PROFILE\0") ? segment : null;
  if (marker === APP14) return isAscii(data, "Adobe") ? segment : null;
  return (marker > APP0 && marker <= APP15) || marker === COMMENT ? null : segment;
}

/** Где после сжатых данных начинается следующая часть, или -1. */
function scanEnd(bytes: Uint8Array, start: number): number {
  for (let i = start; i + 1 < bytes.length; i += 1) {
    const next = bytes[i + 1] ?? 0;
    // Ноль и метки перезапуска принадлежат самим данным
    if (bytes[i] === 0xff && next !== 0 && next !== 0xff && (next < 0xd0 || next > 0xd7)) return i;
  }
  return -1;
}

/** Возвращает `null`, если это не JPEG или файл поврежден. */
export function cleanJpeg(bytes: Uint8Array): Uint8Array | null {
  if (bytes[0] !== 0xff || bytes[1] !== SOI) return null;
  const parts = [bytes.subarray(0, 2)];
  let orientation = 1;
  let offset = 2;
  while (offset + 4 <= bytes.length || bytes[offset + 1] === EOI) {
    if (bytes[offset] !== 0xff) return null;
    const marker = bytes[offset + 1] ?? 0;
    if (marker === 0xff) {
      offset += 1;
      continue;
    }
    if (marker === EOI) {
      parts.push(Uint8Array.of(0xff, EOI));
      if (orientation !== 1) parts.splice(1, 0, orientationSegment(orientation));
      return joined(parts);
    }
    const end = offset + 2 + (bytes[offset + 2] ?? 0) * 256 + (bytes[offset + 3] ?? 0);
    if (end < offset + 4 || end > bytes.length) return null;
    const segment = bytes.subarray(offset, end);
    if (marker === APP1 && isAscii(segment.subarray(4), "Exif\0")) {
      orientation = readOrientation(segment.subarray(4));
    }
    const kept = keptSegment(marker, segment);
    if (kept) parts.push(kept);
    offset = end;
    if (marker !== SOS) continue;
    const next = scanEnd(bytes, end);
    if (next < 0) return null;
    parts.push(bytes.subarray(end, next));
    offset = next;
  }
  return null;
}

export function joined(parts: Uint8Array[]): Uint8Array {
  const out = new Uint8Array(parts.reduce((sum, part) => sum + part.length, 0));
  let offset = 0;
  for (const part of parts) {
    out.set(part, offset);
    offset += part.length;
  }
  return out;
}

/**
 * Стирает скрытые данные в HEIC, формате фото iPhone. Большинство браузеров его не открывает,
 * поэтому пережать такое фото нельзя. Остаётся только то, из чего складывается картинка:
 * место съёмки, ролик «живого» фото и подписи программ затираются. Данные затираются на месте,
 * поэтому адреса внутри файла не меняются.
 */

import { blankBox, boxesIn, leadingBoxes, Reader, type Box } from "../../shared/mediaBoxes";

/** Остальное на верхнем уровне к картинке не относится, например ролик `mpvd` у Samsung. */
const PICTURE_BOXES = new Set(["ftyp", "meta", "mdat"]);
const META_BOXES = new Set([
  "hdlr", "pitm", "iinf", "iref", "iprp", "iloc", "idat", "grpl", "dinf",
]);
/** Сжатые кадры и правила, как собрать из них картинку. */
const PICTURE_ITEMS = new Set([
  "hvc1", "hev1", "lhv1", "hvt1", "av01", "avc1", "vvc1", "jpeg", "j2k1", "unci",
  "grid", "iden", "iovl", "tmap",
]);
/** Свойства картинки, которые её не меняют: описание, время съёмки и правки. */
const DESCRIPTIONS = new Set(["udes", "altt", "crtt", "mdft", "uuid"]);

type Range = [start: number, end: number];

/** Номера и виды записей внутри файла. */
function readItems(bytes: Uint8Array, iinf: Box): Map<number, string> {
  const version = new Reader(bytes, iinf.start).uint(1);
  const listStart = iinf.start + 4 + (version === 0 ? 2 : 4);
  const items = new Map<number, string>();
  for (const infe of boxesIn(bytes, listStart, iinf.end)) {
    const item = new Reader(bytes, infe.start);
    const itemVersion = item.uint(1);
    // В старых версиях вида нет, картинками такие записи не бывают
    if (itemVersion < 2) continue;
    item.offset += 3;
    const id = item.uint(itemVersion === 2 ? 2 : 4);
    item.offset += 2;
    items.set(id, item.type());
  }
  return items;
}

/**
 * Оставляет от EXIF заголовок с пустым списком полей. Если забить его нулями, строгие
 * программы сочтут файл поврежденным и не откроют фото.
 */
function eraseExif(exif: Uint8Array): void {
  const tiff = 4 + new Reader(exif, 0).uint(4);
  const isLittleEndian = exif[tiff] === 0x49;
  exif.fill(0, tiff + 4);
  if (tiff + 14 > exif.length) throw new RangeError("Размер EXIF");
  // Перед заголовком бывает только «Exif» и два нуля
  exif.fill(0, 10, tiff);
  exif[tiff + (isLittleEndian ? 4 : 7)] = 8;
}

/** Затирает записи, которые не картинка. Возвращает места, которые нужно сохранить. */
function eraseItems(
  bytes: Uint8Array,
  iloc: Box,
  idat: Box | undefined,
  items: Map<number, string>,
): Range[] {
  const reader = new Reader(bytes, iloc.start);
  const version = reader.uint(1);
  reader.offset += 3;
  const sizes = reader.uint(2);
  const [offsetSize, lengthSize, baseSize] = [sizes >> 12, (sizes >> 8) & 15, (sizes >> 4) & 15];
  const indexSize = version === 0 ? 0 : sizes & 15;
  const wideIds = version === 2 ? 4 : 2;
  const count = reader.uint(wideIds);
  const kept: Range[] = [];
  for (let i = 0; i < count; i += 1) {
    const type = items.get(reader.uint(wideIds)) ?? "";
    // Способ 1: адрес отсчитывается от части `idat`, 2: от другой записи, иначе от начала файла
    const method = version === 0 ? 0 : reader.uint(2) & 15;
    reader.offset += 2;
    const base = reader.uint(baseSize) + (method === 1 ? (idat?.start ?? NaN) : 0);
    const extents = reader.uint(2);
    for (let j = 0; j < extents; j += 1) {
      reader.offset += indexSize;
      const start = base + reader.uint(offsetSize);
      const end = start + reader.uint(lengthSize);
      const isPicture = PICTURE_ITEMS.has(type);
      if (method > 1 && isPicture) continue;
      if (method > 1 || !(start < end && end <= bytes.length)) throw new RangeError("Адрес записи");
      kept.push([start, end]);
      if (isPicture) continue;
      const data = bytes.subarray(start, end);
      if (type === "Exif" && j === 0) eraseExif(data);
      else data.fill(0x20);
    }
  }
  return kept;
}

/** Затирает всё, на что картинка не ссылается: там прячутся хвосты вроде ролика. */
function eraseUnused(bytes: Uint8Array, stores: Box[], kept: Range[]): void {
  const isStored = ([start, end]: Range) =>
    stores.some((store) => store.start <= start && end <= store.end);
  if (!kept.every(isStored)) throw new RangeError("Запись вне хранилища");
  const ordered = [...kept].sort((a, b) => a[0] - b[0]);
  for (const store of stores) {
    let offset = store.start;
    for (const [start, end] of ordered) {
      if (start >= store.end || end <= store.start) continue;
      if (start > offset) bytes.fill(0, offset, start);
      offset = Math.max(offset, end);
    }
    bytes.fill(0, offset, store.end);
  }
}

function eraseDescriptions(bytes: Uint8Array, iprp: Box): void {
  for (const group of boxesIn(bytes, iprp.start, iprp.end)) {
    if (group.type !== "ipco") continue;
    for (const property of boxesIn(bytes, group.start, group.end)) {
      if (DESCRIPTIONS.has(property.type)) blankBox(bytes, property);
    }
  }
}

/** Возвращает копию без скрытых данных или `null`, если это не HEIC либо его не разобрать. */
export function cleanHeic(source: Uint8Array): Uint8Array | null {
  const bytes = new Uint8Array(source);
  try {
    const top = leadingBoxes(bytes);
    const meta = top.find((box) => box.type === "meta");
    if (top[0]?.type !== "ftyp" || !meta) return null;
    const parts = boxesIn(bytes, meta.start + 4, meta.end);
    const find = (type: string) => parts.find((box) => box.type === type);
    const [iinf, iloc, iprp, idat] = [find("iinf"), find("iloc"), find("iprp"), find("idat")];
    if (!iinf || !iloc) return null;

    const kept = eraseItems(bytes, iloc, idat, readItems(bytes, iinf));
    const stores = top.filter((box) => box.type === "mdat");
    eraseUnused(bytes, idat ? [...stores, idat] : stores, kept);
    if (iprp) eraseDescriptions(bytes, iprp);
    for (const box of parts) if (!META_BOXES.has(box.type)) blankBox(bytes, box);
    for (const box of top) if (!PICTURE_BOXES.has(box.type)) blankBox(bytes, box);
    const last = top.filter((box) => PICTURE_BOXES.has(box.type)).at(-1);
    return bytes.slice(0, last?.end);
  } catch {
    return null;
  }
}

/**
 * Стирает скрытые данные в HEIC, формате фото iPhone. Большинство браузеров его не открывает,
 * поэтому пережать такое фото нельзя. Данные затираются на месте, размеры и адреса внутри
 * файла не меняются.
 */

/** Записи внутри HEIC, где лежат место съёмки, камера и подписи программ. */
const METADATA_ITEMS = new Set(["Exif", "mime", "uri "]);

interface Box {
  type: string;
  start: number;
  end: number;
}

/** Читает числа подряд. За концом файла бросает `RangeError`. */
class Reader {
  private readonly view: DataView;

  constructor(
    bytes: Uint8Array,
    public offset: number,
  ) {
    this.view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  }

  uint(size: number): number {
    let value = 0;
    for (let i = 0; i < size; i += 1) {
      value = value * 256 + this.view.getUint8(this.offset);
      this.offset += 1;
    }
    return value;
  }

  type(): string {
    return String.fromCharCode(this.uint(1), this.uint(1), this.uint(1), this.uint(1));
  }
}

function boxesIn(bytes: Uint8Array, from: number, to: number): Box[] {
  const boxes: Box[] = [];
  let offset = from;
  while (offset + 8 <= to) {
    const reader = new Reader(bytes, offset);
    let size = reader.uint(4);
    const type = reader.type();
    if (size === 1) size = reader.uint(8);
    if (size === 0) size = to - offset;
    if (size < reader.offset - offset || offset + size > to) throw new RangeError("Размер части");
    boxes.push({ type, start: reader.offset, end: offset + size });
    offset += size;
  }
  return boxes;
}

/** Номера и виды записей со скрытыми данными. */
function metadataItems(bytes: Uint8Array, iinf: Box): Map<number, string> {
  const reader = new Reader(bytes, iinf.start);
  const version = reader.uint(1);
  const listStart = iinf.start + 4 + (version === 0 ? 2 : 4);
  const items = new Map<number, string>();
  for (const infe of boxesIn(bytes, listStart, iinf.end)) {
    const item = new Reader(bytes, infe.start);
    const itemVersion = item.uint(1);
    if (itemVersion < 2) continue;
    item.offset += 3;
    const id = item.uint(itemVersion === 2 ? 2 : 4);
    item.offset += 2;
    const type = item.type();
    if (METADATA_ITEMS.has(type)) items.set(id, type);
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
  exif[tiff + (isLittleEndian ? 4 : 7)] = 8;
}

/** Затирает содержимое записей по таблице их адресов. */
function eraseItems(
  bytes: Uint8Array,
  iloc: Box,
  idat: Box | undefined,
  items: Map<number, string>,
): void {
  const reader = new Reader(bytes, iloc.start);
  const version = reader.uint(1);
  reader.offset += 3;
  const sizes = reader.uint(2);
  const [offsetSize, lengthSize, baseSize] = [sizes >> 12, (sizes >> 8) & 15, (sizes >> 4) & 15];
  const indexSize = version === 0 ? 0 : sizes & 15;
  const wideIds = version === 2 ? 4 : 2;
  const count = reader.uint(wideIds);
  for (let i = 0; i < count; i += 1) {
    const id = reader.uint(wideIds);
    // Способ 1: адрес отсчитывается от части `idat`, а не от начала файла
    const method = version === 0 ? 0 : reader.uint(2) & 15;
    reader.offset += 2;
    const base = reader.uint(baseSize) + (method === 1 ? (idat?.start ?? NaN) : 0);
    const extents = reader.uint(2);
    for (let j = 0; j < extents; j += 1) {
      reader.offset += indexSize;
      const start = base + reader.uint(offsetSize);
      const length = reader.uint(lengthSize);
      const type = items.get(id);
      if (!type) continue;
      if (method > 1 || !(start + length <= bytes.length)) throw new RangeError("Адрес записи");
      const data = bytes.subarray(start, start + length);
      if (type === "Exif" && j === 0) eraseExif(data);
      else data.fill(0x20);
    }
  }
}

/** Возвращает копию без скрытых данных или `null`, если это не HEIC либо его не разобрать. */
export function cleanHeic(source: Uint8Array): Uint8Array | null {
  const bytes = new Uint8Array(source);
  try {
    const top = boxesIn(bytes, 0, bytes.length);
    const meta = top.find((box) => box.type === "meta");
    if (top[0]?.type !== "ftyp" || !meta) return null;
    const parts = boxesIn(bytes, meta.start + 4, meta.end);
    const find = (type: string) => parts.find((box) => box.type === type);
    const iinf = find("iinf");
    const iloc = find("iloc");
    if (!iinf || !iloc) return null;
    eraseItems(bytes, iloc, find("idat"), metadataItems(bytes, iinf));
    return bytes;
  } catch {
    return null;
  }
}

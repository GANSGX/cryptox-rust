import { joined } from "./jpegMetadata";
import type { ZipEntry } from "./zipFiles";

const VERSION = 20;
const UNIX = 3;
const IS_UTF8 = 0x800;
const DEFLATED = 8;
/** 1 января 1980 года, самая ранняя дата в архивах. */
const NO_DATE = 0x0021;

const CRC_TABLE = Uint32Array.from({ length: 256 }, (_, index) => {
  let value = index;
  for (let bit = 0; bit < 8; bit += 1) value = value & 1 ? 0xedb88320 ^ (value >>> 1) : value >>> 1;
  return value;
});

function crc32(bytes: Uint8Array): number {
  let crc = 0xffffffff;
  for (const byte of bytes) crc = (CRC_TABLE[(crc ^ byte) & 0xff] ?? 0) ^ (crc >>> 8);
  return ~crc >>> 0;
}

/** Сжимает сам браузер в стороне от страницы, поэтому она не замирает. */
async function deflate(bytes: Uint8Array): Promise<Uint8Array> {
  const packed = new Blob([bytes as BlobPart]).stream().pipeThrough(new CompressionStream("deflate-raw"));
  return new Uint8Array(await new Response(packed).arrayBuffer());
}

/** Числа по два и четыре байта, младшим вперёд. */
function record(fields: [size: 2 | 4, value: number][]): Uint8Array {
  const bytes = new Uint8Array(fields.reduce((sum, [size]) => sum + size, 0));
  const view = new DataView(bytes.buffer);
  let at = 0;
  for (const [size, value] of fields) {
    if (size === 2) view.setUint16(at, value, true);
    else view.setUint32(at, value, true);
    at += size;
  }
  return bytes;
}

/** Собирает архив заново: без дат, комментариев и служебных полей архиватора. */
export async function writeZip(entries: ZipEntry[]): Promise<Uint8Array> {
  const files: Uint8Array[] = [];
  const list: Uint8Array[] = [];
  let offset = 0;
  for (const { name, bytes, isStored, unixMode } of entries) {
    const path = new TextEncoder().encode(name);
    const packed = isStored ? bytes : await deflate(bytes);
    const about: [2 | 4, number][] = [
      [2, VERSION], [2, IS_UTF8], [2, isStored ? 0 : DEFLATED], [2, 0], [2, NO_DATE],
      [4, crc32(bytes)], [4, packed.length], [4, bytes.length], [2, path.length], [2, 0],
    ];
    const head = record([[4, 0x04034b50], ...about]);
    const madeBy = unixMode ? (UNIX << 8) | VERSION : VERSION;
    const attributes = unixMode * 0x10000;
    list.push(
      record([[4, 0x02014b50], [2, madeBy], ...about, [2, 0], [2, 0], [2, 0], [4, attributes], [4, offset]]),
      path,
    );
    files.push(head, path, packed);
    offset += head.length + path.length + packed.length;
  }
  const listSize = list.reduce((sum, part) => sum + part.length, 0);
  const end = record([
    [4, 0x06054b50], [2, 0], [2, 0], [2, entries.length], [2, entries.length],
    [4, listSize], [4, offset], [2, 0],
  ]);
  return joined([...files, ...list, end]);
}

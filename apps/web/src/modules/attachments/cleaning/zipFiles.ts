import { inflateSync } from "fflate";

/** Больше распаковывать опасно: так устроены «архивные бомбы». */
const MAX_UNPACKED_BYTES = 400 * 1024 * 1024;
const MAX_ENTRIES = 20_000;
const CENTRAL_ENTRY = 0x02014b50;
const END_RECORD = 0x06054b50;
const LOCAL_ENTRY = 0x04034b50;
const STORED = 0;
const DEFLATED = 8;
const IS_ENCRYPTED = 1;
const IS_UTF8 = 0x800;
const UNIX = 3;

export interface ZipEntry {
  name: string;
  bytes: Uint8Array;
  isStored: boolean;
  /** Права Unix, если файл можно запускать или это ссылка. Иначе 0. */
  unixMode: number;
}

export type ZipContent =
  | { status: "ok"; entries: ZipEntry[] }
  /** Под паролем или сжат способом, который здесь не распаковать. */
  | { status: "locked" }
  | { status: "too_big" }
  | { status: "broken" };

/** Имена без пометки о кодировке: архиваторы Mac пишут UTF-8, а Windows кириллицу DOS. */
function decodeName(raw: Uint8Array, isUtf8: boolean): string {
  try {
    return new TextDecoder("utf-8", { fatal: !isUtf8 }).decode(raw);
  } catch {
    return new TextDecoder("ibm866").decode(raw);
  }
}

/** Запускаемые файлы и ссылки без прав Unix перестали бы работать. */
function keptMode(madeBy: number, attributes: number): number {
  const mode = madeBy >> 8 === UNIX ? attributes >>> 16 : 0;
  const isLink = (mode & 0xf000) === 0xa000;
  const isRunnable = (mode & 0xf000) === 0x8000 && (mode & 0o111) !== 0;
  return isLink || isRunnable ? mode : 0;
}

function findEnd(view: DataView): number {
  const first = Math.max(0, view.byteLength - 22 - 0xffff);
  for (let offset = view.byteLength - 22; offset >= first; offset -= 1) {
    if (view.getUint32(offset, true) === END_RECORD) return offset;
  }
  return -1;
}

export function readZip(bytes: Uint8Array): ZipContent {
  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  try {
    const end = findEnd(view);
    if (end < 0) return { status: "broken" };
    const count = view.getUint16(end + 10, true);
    if (count > MAX_ENTRIES) return { status: "too_big" };
    const entries: ZipEntry[] = [];
    let unpacked = 0;
    let at = view.getUint32(end + 16, true);
    for (let i = 0; i < count; i += 1) {
      if (view.getUint32(at, true) !== CENTRAL_ENTRY) return { status: "broken" };
      const flags = view.getUint16(at + 8, true);
      const method = view.getUint16(at + 10, true);
      if (flags & IS_ENCRYPTED || (method !== STORED && method !== DEFLATED)) return { status: "locked" };
      const packedSize = view.getUint32(at + 20, true);
      const size = view.getUint32(at + 24, true);
      unpacked += size;
      if (unpacked > MAX_UNPACKED_BYTES) return { status: "too_big" };
      const nameLength = view.getUint16(at + 28, true);
      const local = view.getUint32(at + 42, true);
      if (view.getUint32(local, true) !== LOCAL_ENTRY) return { status: "broken" };
      const start = local + 30 + view.getUint16(local + 26, true) + view.getUint16(local + 28, true);
      const packed = bytes.subarray(start, start + packedSize);
      if (packed.length !== packedSize) return { status: "broken" };
      entries.push({
        name: decodeName(bytes.subarray(at + 46, at + 46 + nameLength), (flags & IS_UTF8) !== 0),
        bytes: method === STORED ? packed : inflateSync(packed, { out: new Uint8Array(size) }),
        isStored: method === STORED,
        unixMode: keptMode(view.getUint16(at + 4, true), view.getUint32(at + 38, true)),
      });
      at += 46 + nameLength + view.getUint16(at + 30, true) + view.getUint16(at + 32, true);
    }
    return { status: "ok", entries };
  } catch {
    return { status: "broken" };
  }
}

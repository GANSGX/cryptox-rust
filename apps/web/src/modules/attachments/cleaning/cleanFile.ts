/** Единственный вход: через него проходит каждый файл, который человек отправляет документом. */

import { ClientError } from "../../../lib/errors";
import { fileKind } from "./fileKinds";
import { cleanHeic } from "./heicMetadata";
import { cleanImage } from "./imageMetadata";
import { cleanJpeg } from "./jpegMetadata";
import { cleanMedia } from "./mediaMetadata";
import { cleanOffice } from "./officeMetadata";
import { cleanOpenDocument } from "./openDocumentMetadata";
import { cleanPdf } from "./pdfMetadata";
import { cleanSvg } from "./svgMetadata";
import { readZip, type ZipEntry } from "./zipFiles";
import { writeZip } from "./zipWriter";

/** Архив в архиве глубже этого почти наверняка ловушка. */
const MAX_DEPTH = 4;
/** Картинки Windows внутри документов: о человеке в них ничего нет, кроме описания в начале. */
const METAFILE = /\.(?:emf|wmf)$/i;
/** Следы системы, о которых отправитель обычно не знает: миниатюры, папки, имя компьютера. */
const SYSTEM_JUNK = /(?:^|\/)(?:__MACOSX\/|\.DS_Store$|Thumbs\.db$|desktop\.ini$|\._[^/]*$)/i;
/** Программы и книги: в подписанном файле нельзя менять ни байта. */
const PACKAGES = new Set([
  "AndroidManifest.xml", "AppxManifest.xml", "META-INF/MANIFEST.MF", "META-INF/container.xml",
]);

type ZipPurpose = "office" | "open_document" | "unreadable" | "archive" | "plain";

function zipPurpose(entries: ZipEntry[], name: string): ZipPurpose {
  const names = entries.map((entry) => entry.name);
  if (names.some((path) => /^(?:word|xl|ppt|visio)\//.test(path))) return "office";
  const mimetype = entries.find((entry) => entry.name === "mimetype");
  const type = mimetype ? new TextDecoder().decode(mimetype.bytes) : "";
  if (type.startsWith("application/vnd.oasis.opendocument")) return "open_document";
  // Документы Apple и XPS
  if (names.some((path) => /\.(?:iwa|fdseq)$/i.test(path))) return "unreadable";
  if (names.some((path) => PACKAGES.has(path))) return "plain";
  return /\.zip$/i.test(name) ? "archive" : "plain";
}

/** Описание в заголовке EMF: программа и имя рисунка. */
function cleanMetafile(bytes: Uint8Array): Uint8Array {
  const clean = bytes.slice();
  if (clean.length < 88) return clean;
  const view = new DataView(clean.buffer);
  if (view.getUint32(0, true) !== 1 || view.getUint32(40, true) !== 0x464d4520) return clean;
  const length = view.getUint32(60, true) * 2;
  const start = view.getUint32(64, true);
  if (start >= 88) clean.fill(0, start, start + length);
  return clean;
}

async function cleanEntries(entries: ZipEntry[], depth: number): Promise<ZipEntry[] | null> {
  const kept: ZipEntry[] = [];
  for (const entry of entries) {
    if (SYSTEM_JUNK.test(entry.name)) continue;
    const bytes = await cleanBytes(entry.name, entry.bytes, depth);
    if (!bytes) return null;
    kept.push({ ...entry, bytes });
  }
  return kept;
}

async function cleanZip(name: string, bytes: Uint8Array, depth: number): Promise<Uint8Array | null> {
  const zip = readZip(bytes);
  if (zip.status !== "ok") {
    const isDocument = fileKind(new Uint8Array(0), name) !== "plain";
    const isArchive = /\.zip$/i.test(name);
    // В архив под паролем не заглянуть, туда ничего и не видно без пароля
    return !isDocument && (!isArchive || zip.status === "locked") ? bytes : null;
  }
  const inside = (path: string, content: Uint8Array) => cleanBytes(path, content, depth + 1);
  switch (zipPurpose(zip.entries, name)) {
    case "office":
      return rebuilt(await cleanOffice(zip.entries, inside));
    case "open_document":
      return rebuilt(await cleanOpenDocument(zip.entries, inside));
    case "archive":
      return rebuilt(await cleanEntries(zip.entries, depth + 1));
    case "unreadable":
      return null;
    default:
      return bytes;
  }
}

const rebuilt = (entries: ZipEntry[] | null) => entries && writeZip(entries);

/** Содержимое без скрытых данных. `null`: убрать их не получается. */
export async function cleanBytes(
  name: string,
  bytes: Uint8Array,
  depth = 0,
): Promise<Uint8Array | null> {
  if (depth > MAX_DEPTH) return null;
  if (METAFILE.test(name)) return cleanMetafile(bytes);
  switch (fileKind(bytes, name)) {
    case "jpeg":
      return cleanJpeg(bytes);
    case "image":
      return cleanImage(bytes)?.bytes ?? null;
    case "heic":
      return cleanHeic(bytes);
    case "svg":
      return cleanSvg(bytes);
    case "pdf":
      return cleanPdf(bytes, (path, content) => cleanBytes(path, content, depth + 1));
    case "zip":
      return cleanZip(name, bytes, depth);
    case "media":
      return cleanMedia(bytes);
    case "unreadable":
      return null;
    default:
      return bytes;
  }
}

/** Уже очищенные файлы: перед отправкой они проходят здесь ещё раз. */
const cleaned = new WeakSet<File>();

/** Убирает из файла скрытые данные. Если это невозможно, бросает ошибку: такой файл не уйдёт. */
export async function cleanFile(file: File): Promise<File> {
  if (cleaned.has(file)) return file;
  const source = new Uint8Array(await file.arrayBuffer());
  const bytes = await cleanBytes(file.name, source).catch(() => null);
  if (!bytes) {
    throw new ClientError(
      `Из «${file.name}» не убрать скрытые данные. Сохраните файл как DOCX, PDF, JPEG или MP4`,
    );
  }
  const ready =
    bytes === source ? file : new File([bytes as BlobPart], file.name, { type: file.type });
  cleaned.add(ready);
  return ready;
}

/**
 * Убирает из PDF автора, даты, программу, подписи и историю правок. Файл собирается заново
 * только из того, что видно на страницах: старые версии внутри него не сохраняются.
 */

import {
  decodePDFRawStream,
  PDFArray,
  PDFDict,
  PDFHeader,
  PDFHexString,
  PDFInvalidObject,
  PDFName,
  PDFNull,
  PDFParser,
  PDFRawStream,
  PDFRef,
  PDFStreamWriter,
  PDFString,
  type PDFContext,
  type PDFObject,
} from "pdf-lib";
import type { CleanInside } from "./officeMetadata";
import { cleanJpeg, joined } from "./jpegMetadata";
import { leadingBoxes } from "../../shared/mediaBoxes";
import { withoutFolders } from "./xmlEdit";

/** Сколько частей разбирать подряд, чтобы страница не замирала. */
const OBJECTS_PER_TICK = 500;
const key = (name: string) => PDFName.of(name);
const JPEG = key("DCTDecode");
const JPEG_2000 = key("JPXDecode");
const PRIVATE_KEYS = [
  "Metadata", "PieceInfo", "LastModified", "SpiderInfo", "Thumb", "CreationDate", "ModDate",
  "CreatorInfo", "Perms", "DSS",
].map(key);
/** Кто и когда оставил пометку. У полей формы `T` это имя поля, его трогать нельзя. */
const NOTE_KEYS = ["T", "M", "NM"].map(key);
/** Здесь программы оставляют путь к файлу на компьютере автора. */
const PATH_KEYS = ["F", "UF", "URI", "Alt"].map(key);
/** Части JPEG 2000 с описанием, а не с картинкой. */
const JP2_PRIVATE = new Set(["xml ", "uuid", "uinf"]);

function cleanDict(dict: PDFDict): void {
  for (const name of PRIVATE_KEYS) dict.delete(name);
  const subtype = dict.get(key("Subtype"));
  if (dict.has(key("Rect")) && subtype && subtype !== key("Widget")) {
    for (const name of NOTE_KEYS) dict.delete(name);
  }
  // В электронной подписи лежит сертификат с именем, а после правок она всё равно неверна
  if (dict.get(key("FT")) === key("Sig")) dict.delete(key("V"));
  for (const name of PATH_KEYS) {
    const value = dict.get(name);
    if (!(value instanceof PDFString || value instanceof PDFHexString)) continue;
    const text = value.decodeText();
    const clean = withoutFolders(text);
    if (clean !== text) dict.set(name, PDFHexString.fromText(clean));
  }
}

/** Значения, которые бывают и одиночными, и списком: способы сжатия и их настройки. */
function listOf(dict: PDFDict, name: string): PDFObject[] {
  const value = dict.lookup(key(name));
  if (value instanceof PDFArray) return value.asArray().map((item) => dict.context.lookup(item) ?? PDFNull);
  return value ? [value] : [];
}

/** Снимает с картинки внешние слои сжатия. Остаётся сам файл JPEG. */
function unwrapped({ dict, contents }: PDFRawStream, outer: PDFObject[]): Uint8Array {
  if (outer.length === 0) return contents;
  const { context } = dict;
  const layers = PDFDict.withContext(context);
  layers.set(key("Filter"), context.obj(outer));
  const settings = listOf(dict, "DecodeParms").slice(0, outer.length);
  if (settings.length === outer.length) layers.set(key("DecodeParms"), context.obj(settings));
  return decodePDFRawStream(PDFRawStream.of(layers, contents)).decode();
}

function cleanJpeg2000(bytes: Uint8Array): Uint8Array {
  const boxes = leadingBoxes(bytes);
  if (boxes.length === 0) return bytes;
  return joined(
    boxes.filter((box) => !JP2_PRIVATE.has(box.type)).map((box) => bytes.subarray(box.head, box.end)),
  );
}

/** Картинки лежат в PDF целыми файлами, вместе с местом съёмки. */
async function cleanStream(
  context: PDFContext,
  stream: PDFRawStream,
  cleanInside: CleanInside,
): Promise<PDFRawStream | null> {
  const { dict } = stream;
  if (dict.get(key("Type")) === key("EmbeddedFile")) {
    const bytes = await cleanInside("", decodePDFRawStream(stream).decode());
    // Прежнее описание с датами остаётся в старом файле
    const file = bytes && context.flateStream(bytes);
    const subtype = dict.get(key("Subtype"));
    if (file && subtype) file.dict.set(key("Subtype"), subtype);
    file?.dict.set(key("Type"), key("EmbeddedFile"));
    return file;
  }
  const filters = listOf(dict, "Filter");
  const last = filters.at(-1);
  if (last !== JPEG && last !== JPEG_2000) return stream;
  const packed = unwrapped(stream, filters.slice(0, -1));
  const image = last === JPEG ? cleanJpeg(packed) : cleanJpeg2000(packed);
  if (!image) return null;
  const settings = listOf(dict, "DecodeParms")[filters.length - 1];
  dict.set(key("Filter"), last);
  dict.delete(key("DecodeParms"));
  if (settings instanceof PDFDict) dict.set(key("DecodeParms"), settings);
  return PDFRawStream.of(dict, image);
}

/** Обходит всё, на что ссылается документ. Возвращает номера нужных частей. */
async function cleanReachable(
  context: PDFContext,
  cleanInside: CleanInside,
): Promise<Set<PDFRef> | null> {
  const used = new Set<PDFRef>();
  const queue: (PDFObject | undefined)[] = [context.trailerInfo.Root];
  while (queue.length > 0) {
    const item = queue.pop();
    if (item instanceof PDFInvalidObject) return null;
    if (item instanceof PDFRef) {
      if (used.has(item)) continue;
      used.add(item);
      const target = context.lookup(item);
      if (target instanceof PDFRawStream) {
        cleanDict(target.dict);
        const clean = await cleanStream(context, target, cleanInside);
        if (!clean) return null;
        context.assign(item, clean);
        queue.push(clean.dict);
      } else {
        queue.push(target);
      }
    } else if (item instanceof PDFArray) {
      queue.push(...item.asArray());
    } else if (item instanceof PDFDict) {
      cleanDict(item);
      queue.push(...item.values());
    }
  }
  return used;
}

/** Возвращает `null`, если файл под паролем, повреждён или внутри есть то, что не очистить. */
export async function cleanPdf(
  bytes: Uint8Array,
  cleanInside: CleanInside,
): Promise<Uint8Array | null> {
  const context = await PDFParser.forBytesWithOptions(bytes, OBJECTS_PER_TICK).parseDocument();
  const { trailerInfo } = context;
  if (trailerInfo.Encrypt || !context.lookupMaybe(trailerInfo.Root, PDFDict)) return null;
  trailerInfo.Info = undefined;
  trailerInfo.ID = undefined;
  const used = await cleanReachable(context, cleanInside);
  if (!used) return null;
  for (const [ref] of context.enumerateIndirectObjects()) {
    if (!used.has(ref)) context.delete(ref);
  }
  context.header = PDFHeader.forVersion(1, 7);
  return PDFStreamWriter.forContext(context, OBJECTS_PER_TICK).serializeToBuffer();
}

/** Чем файл является на самом деле. Имя и тип подводят, поэтому сначала смотрим на содержимое. */
export type FileKind =
  | "jpeg"
  | "image"
  | "heic"
  | "svg"
  | "pdf"
  | "zip"
  | "media"
  /** Скрытые данные внутри есть, а надёжно убрать их здесь нельзя. */
  | "unreadable"
  /** Простой текст, программы и прочее, где о человеке ничего не пишут. */
  | "plain";

const HEIC_BRANDS = /^(?:hei[cfmsx]|hev[cmsx]|mif[12]|msf1|avi[fs])$/;
/** Старые документы Office, RTF, Photoshop, PostScript, TIFF и RAW, чертежи, старое видео. */
const UNREADABLE_STARTS = [
  "\xd0\xcf\x11\xe0", "{\\rt", "8BPS", "%!PS", "\xc5\xd0\xd3\xc6",
  "II*\0", "IIRO", "IIRS", "IIU\0", "II\xbc", "MM\0*", "MM\0+", "MMOR", "FUJIFILM",
  "AT&TFORM", "\x30\x26\xb2\x75\x8e\x66\xcf\x11", "FLV", "\0\0\0\x0cjP  ", "\0\0\0\x0cJXL ", "\xff\x0a",
  // Ярлык Windows хранит имя компьютера и путь
  "L\0\0\0\x01\x14\x02\0",
];
const UNREADABLE = [
  /^AC10\d\d/,
  // Видеокамеры: метка в начале каждого куска по 188 или 192 байта
  /^G[\s\S]{187}G/,
  /^[\s\S]{4}G[\s\S]{191}G/,
  /^RIFF[\s\S]{4}(?:AVI |CDR)/,
  /^FORM[\s\S]{4}AIF[FC]/,
];
const MEDIA_STARTS = ["\x1a\x45\xdf\xa3", "OggS", "fLaC", "ID3"];
const WAVE = /^RIFF[\s\S]{4}WAVE/;
const ZIP_STARTS = ["PK\x03\x04", "PK\x05\x06"];
const IMAGE = [/^\x89PNG\r\n/, /^GIF8[79]a/, /^RIFF[\s\S]{4}WEBP/];
/** По расширению понятно, что скрытые данные должны быть, хотя содержимое незнакомо. */
const MUST_BE_KNOWN =
  /\.(?:jpe?g|png|gif|webp|hei[cf]|avif|tiff?|dng|cr[23]|nef|arw|orf|rw2|raf|psd|ai|eps|svg|pdf|docx?|docm|dot[xm]?|xls[xmb]?|xlt[xm]?|pptx?|pptm|pps[xm]?|pot[xm]?|od[tspg]|rtf|vsdx?|dwg|mp4|m4[av]|mov|3gp|mkv|webm|avi|wmv|flv|mpe?g|jxl|jp2|indd|lnk|mp3|aac|ogg|oga|opus|flac|wav|wma|aiff?|ape|wv)$/i;
/** У звука в MP3 и AAC нет подписи в начале, только метка кадра. */
const isSoundFrame = (head: string, name: string) =>
  /^\xff[\xe0-\xff]/.test(head) && /\.(?:mp[23]|aac)$/i.test(name);

const latin = (bytes: Uint8Array) => {
  let text = "";
  for (const byte of bytes) text += String.fromCharCode(byte);
  return text;
};

export function fileKind(bytes: Uint8Array, name: string): FileKind {
  const head = latin(bytes.subarray(0, 1024));
  const matches = (pattern: RegExp) => pattern.test(head);
  const startsWith = (start: string) => head.startsWith(start);
  if (head.startsWith("\xff\xd8\xff")) return "jpeg";
  if (IMAGE.some(matches)) return "image";
  if (head.slice(4, 8) === "ftyp") {
    const brand = head.slice(8, 12);
    if (brand === "crx ") return "unreadable";
    return HEIC_BRANDS.test(brand) ? "heic" : "media";
  }
  // Проект Illustrator снаружи выглядит как PDF, но после очистки перестал бы открываться в нём
  if (head.includes("%PDF-")) return /\.ai$/i.test(name) ? "unreadable" : "pdf";
  if (ZIP_STARTS.some(startsWith)) return "zip";
  // Установщики Windows устроены как старые документы, но о человеке ничего не хранят
  if (/\.ms[ip]$/i.test(name)) return "plain";
  if (UNREADABLE_STARTS.some(startsWith) || UNREADABLE.some(matches)) return "unreadable";
  if (MEDIA_STARTS.some(startsWith) || WAVE.test(head) || isSoundFrame(head, name)) return "media";
  if (/\.svg$/i.test(name) || /^(?:\xef\xbb\xbf)?\s*(?:<[?!][^>]*>\s*)*<(?:\w+:)?svg[\s>]/.test(head)) return "svg";
  return MUST_BE_KNOWN.test(name) ? "unreadable" : "plain";
}

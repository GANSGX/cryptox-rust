import { cleanImage } from "./imageMetadata";
import { cleanJpeg } from "./jpegMetadata";

const DATA_URL = /^data:([^;,]*);base64,([\s\S]*)$/;

const toBytes = (base64: string) =>
  Uint8Array.from(atob(base64.replace(/\s|&#(?:10|13|xA|xD);/gi, "")), (char) => char.charCodeAt(0));

function toBase64(bytes: Uint8Array): string {
  let text = "";
  for (const byte of bytes) text += String.fromCharCode(byte);
  return btoa(text);
}

/** Очищает картинку, записанную прямо в адресе `data:`. `null`: не получилось. */
export function cleanEmbeddedImage(url: string): string | null {
  const [, type, data] = DATA_URL.exec(url) ?? [];
  if (type === undefined || data === undefined) return null;
  try {
    const bytes = toBytes(data);
    const clean = cleanJpeg(bytes) ?? cleanImage(bytes)?.bytes;
    return clean ? `data:${type};base64,${toBase64(clean)}` : null;
  } catch {
    return null;
  }
}

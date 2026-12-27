/** Убирает авторов, даты и настройки принтера из ODT, ODS и ODP. Правки и примечания остаются. */

import type { CleanInside } from "./officeMetadata";
import {
  decodeXml,
  editAttributes,
  encodeXml,
  localName,
  People,
  removeElements,
  withoutFolders,
} from "./xmlEdit";
import type { ZipEntry } from "./zipFiles";

const MANIFEST = "META-INF/manifest.xml";
/** `ObjectReplacements`: запасные картинки, программа рисует их сама. */
const DROPPED_PARTS = [
  /(^|\/)meta\.xml$/,
  /^Thumbnails\//,
  /(^|\/)ObjectReplacements\//,
  /^META-INF\/(?:document|macro)signatures\.xml$/,
  /(^|\/)layout-cache$/,
];
/** Свойства с принтером, отпечатком правок и адресами баз данных. */
const PRIVATE_SETTING =
  /<config:config-item\s[^>]*config:name="(?:Printer[^"]*|Rsid[^"]*|CurrentDatabase[^"]*|PrivateData|SaveVersion[^"]*)"[^>]*?(?:\/>|>[\s\S]*?<\/config:config-item>)/g;
const PRIVATE_ELEMENTS = ["creation-date", "creator-initials", "sender-initials", "printed-by"];

function cleanPart(xml: string, people: People): string {
  let next = xml.replace(PRIVATE_SETTING, "").replace(/<!--[\s\S]*?-->/g, "");
  next = next.replace(
    /(<dc:creator>)([^<]*)(<\/dc:creator>)/g,
    (_, start: string, name: string, end: string) => start + people.alias(name) + end,
  );
  // `dc:date` обязательна у правок, `text:date` это дата в самом тексте
  next = next.replace(/(<dc:date>)[^<]*(<\/dc:date>)/g, "$12000-01-01T00:00:00$2");
  next = removeElements(next, PRIVATE_ELEMENTS);
  return editAttributes(next, (name, value) =>
    /rsid$/i.test(localName(name)) ? null : withoutFolders(value),
  );
}

/** Возвращает `null`, если документ под паролем или внутри есть то, что не очистить. */
export async function cleanOpenDocument(
  entries: ZipEntry[],
  cleanInside: CleanInside,
): Promise<ZipEntry[] | null> {
  const people = new People();
  const isDropped = (name: string) => DROPPED_PARTS.some((pattern) => pattern.test(name));
  const kept: ZipEntry[] = [];
  for (const entry of entries) {
    const { name } = entry;
    if (isDropped(name)) continue;
    if (!name.endsWith(".xml")) {
      const bytes = name.endsWith("/") ? entry.bytes : await cleanInside(name, entry.bytes);
      if (!bytes) return null;
      kept.push({ ...entry, bytes });
      continue;
    }
    let xml = decodeXml(entry.bytes);
    if (xml === null || xml.includes("<manifest:encryption-data")) return null;
    if (name === MANIFEST) {
      xml = xml.replace(/<manifest:file-entry\s[^>]*>/g, (part) =>
        isDropped(/full-path="([^"]*)"/.exec(part)?.[1] ?? "") ? "" : part,
      );
    } else {
      xml = cleanPart(xml, people);
    }
    kept.push({ ...entry, bytes: encodeXml(xml) });
  }
  return kept;
}

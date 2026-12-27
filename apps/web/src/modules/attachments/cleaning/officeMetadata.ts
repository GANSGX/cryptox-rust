/**
 * Убирает из DOCX, XLSX и PPTX всё, что выдаёт людей: авторов, даты, почту, имена компьютеров
 * и принтеров. Текст, правки и примечания остаются, вместо имён в них «Author 1», «Author 2».
 */

import {
  decodeXml,
  editAttributes,
  editElements,
  encodeXml,
  localName,
  People,
  removeComments,
  removeElements,
  withoutFolders,
} from "./xmlEdit";
import type { ZipEntry } from "./zipFiles";

/** Очищает файл внутри документа. `null`: убрать скрытые данные не получается. */
export type CleanInside = (name: string, bytes: Uint8Array) => Promise<Uint8Array | null>;

const CONTENT_TYPES = "[Content_Types].xml";
/** Свойства, миниатюры, подписи и сведения программ. Без этих частей документ открывается. */
const DROPPED_PARTS = [
  /^docProps\//i,
  /^customXml\//i,
  /^_xmlsignatures\//i,
  /^docMetadata\//i,
  /(^|\/)printerSettings\//i,
  /(^|\/)documenttasks\//i,
  /^word\/people\.xml$/i,
  /^word\/recipientData/i,
  /^ppt\/changesInfos\//i,
  /^ppt\/revisionInfo\.xml$/i,
  /^xl\/revisions\//i,
];
const DROPPED_LINKS =
  /\/(?:core-properties|extended-properties|custom-properties|thumbnail|attachedTemplate|mailMergeSource|mailMergeHeaderSource|origin|signature)$/;
const DROPPED_ELEMENTS = [
  "rsids", "attachedTemplate", "docVars", "mailMerge", "absPath", "printerSettings", "fileSharing",
];

/** Имена. Обязательны по формату, поэтому подменяются. */
const PERSON_ATTRIBUTES = new Set(["author", "userName", "userId"]);
/** Где имя лежит в свойстве с общим названием: у таблиц Excel тоже есть `displayName`. */
const NAMED_PEOPLE = new Set(["cmAuthor:name", "author:name", "person:displayName"]);
const DROPPED_ATTRIBUTES = new Set(["refreshedBy", "refreshedDate", "refreshedDateIso"]);
/** Дату в этих свойствах формат разрешает не указывать. */
const OPTIONAL_DATES = new Set(["date", "dateUtc", "dt", "dT"]);
const REQUIRED_DATES = new Set(["created", "modified", "dateTime", "createdOn"]);
const DATE = /^\d{4}-\d\d-\d\dT/;
const NO_DATE = "2000-01-01T00:00:00Z";

/** Для этих частей правил нет, и внутри бывают пути, имена и макросы. */
const UNREADABLE = /\.(?:bin|tiff?|wdp|jxr)$/i;
const XML_PART = /\.(?:xml|rels|vml)$/i;

function cleanAttribute(people: People, name: string, value: string, tag: string): string | null {
  const local = localName(name);
  if (/^rsid/i.test(local) || DROPPED_ATTRIBUTES.has(local)) return null;
  if (PERSON_ATTRIBUTES.has(local)) return people.alias(value);
  if (NAMED_PEOPLE.has(`${tag}:${local}`)) return people.alias(value);
  if (local === "initials") return "A";
  if (local === "providerId") return "None";
  if (OPTIONAL_DATES.has(local) && DATE.test(value)) return null;
  if (REQUIRED_DATES.has(local) && DATE.test(value)) return NO_DATE;
  // Ссылка на настройки принтера, самих настроек больше нет
  if (tag === "pageSetup" && name.includes(":") && local === "id") return null;
  if (tag === "dbPr" && local === "connection") return "";
  // Формат даты вида `h:\ mm` похож на путь
  return local === "formatCode" ? value : withoutFolders(value);
}

function cleanPart(xml: string, people: People): string {
  let next = removeElements(xml, DROPPED_ELEMENTS);
  next = editAttributes(next, (name, value, tag) => cleanAttribute(people, name, value, tag));
  next = editElements(next, ["instrText"], withoutFolders);
  return removeComments(next);
}

/** Примечания Excel: имя стоит в списке авторов и ещё раз в начале самого текста. */
function cleanSheetComments(xml: string, people: People): string {
  const names: string[] = [];
  const next = editElements(xml, ["author"], (name) => {
    // Так Excel связывает примечание с обсуждением, имени здесь нет
    if (name.startsWith("tc={")) return name;
    names.push(name);
    return people.alias(name);
  });
  return editElements(next, ["t"], (text) => {
    const name = names.find((known) => known && text.startsWith(`${known}:`));
    return name ? people.alias(name) + text.slice(name.length) : text;
  });
}

/** Полный путь части, на которую ссылается `target` из файла связей. */
function resolveTarget(relsName: string, target: string): string {
  if (target.startsWith("/")) return target.slice(1);
  const path = relsName.split("/").slice(0, -2);
  for (const step of target.split("/")) {
    if (step === "..") path.pop();
    else if (step !== ".") path.push(step);
  }
  return path.join("/");
}

const attributeOf = (element: string, name: string) =>
  new RegExp(`\\s${name}\\s*=\\s*["']([^"']*)["']`).exec(element)?.[1] ?? "";

/** Части, которые не нужны самому документу, вместе с теми, на кого указывают их связи. */
function droppedParts(entries: ZipEntry[]): Set<string> {
  const dropped = new Set<string>();
  for (const { name } of entries) {
    if (DROPPED_PARTS.some((pattern) => pattern.test(name))) dropped.add(name);
  }
  for (const { name, bytes } of entries) {
    if (!name.endsWith(".rels")) continue;
    for (const link of (decodeXml(bytes) ?? "").match(/<(?:\w+:)?Relationship\s[^<>]*>/g) ?? []) {
      const isInside = attributeOf(link, "TargetMode") !== "External";
      if (isInside && DROPPED_LINKS.test(attributeOf(link, "Type"))) {
        dropped.add(resolveTarget(name, attributeOf(link, "Target")));
      }
    }
  }
  return dropped;
}

function cleanLinks(name: string, xml: string, dropped: Set<string>): string {
  return xml.replace(
    /<((?:\w+:)?Relationship)\s[^<>]*(?:\/>|>\s*<\/\1>)/g,
    (link) => {
      const isDropped =
        DROPPED_LINKS.test(attributeOf(link, "Type")) ||
        (attributeOf(link, "TargetMode") !== "External" &&
          dropped.has(resolveTarget(name, attributeOf(link, "Target"))));
      return isDropped ? "" : link;
    },
  );
}

/** Возвращает `null`, если внутри есть то, из чего скрытые данные не убрать, например макросы. */
export async function cleanOffice(
  entries: ZipEntry[],
  cleanInside: CleanInside,
): Promise<ZipEntry[] | null> {
  const people = new People();
  const dropped = droppedParts(entries);
  const kept: ZipEntry[] = [];
  for (const entry of entries) {
    const { name } = entry;
    if (dropped.has(name) || name.endsWith("/")) continue;
    if (name !== CONTENT_TYPES && !XML_PART.test(name)) {
      const bytes = UNREADABLE.test(name) ? null : await cleanInside(name, entry.bytes);
      if (!bytes) return null;
      kept.push({ ...entry, bytes });
      continue;
    }
    let xml = decodeXml(entry.bytes);
    if (xml === null) return null;
    if (name === CONTENT_TYPES) {
      xml = xml.replace(/<(?:\w+:)?Override\s[^<>]*>/g, (part) =>
        dropped.has(attributeOf(part, "PartName").slice(1)) ? "" : part,
      );
    } else {
      if (name.endsWith(".rels")) xml = cleanLinks(name, xml, dropped);
      if (/^xl\/(?:.*\/)?comments?[^/]*\.xml$/.test(name)) xml = cleanSheetComments(xml, people);
      xml = cleanPart(xml, people);
    }
    kept.push({ ...entry, bytes: encodeXml(xml) });
  }
  return kept;
}

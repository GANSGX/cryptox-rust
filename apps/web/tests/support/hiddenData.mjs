// Файлы с метками во всех местах, где программы оставляют сведения о человеке.
import assert from "node:assert/strict";
import { strFromU8, strToU8, unzipSync, zipSync } from "fflate";

export const SECRET = "SEKRET";
const DATE = "2024-05-01T10:00:00Z";
const REL = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const PACKAGE = "http://schemas.openxmlformats.org/package/2006";

const segment = (marker, body) =>
  Buffer.concat([Buffer.from([0xff, marker, (body.length + 2) >> 8, (body.length + 2) & 255]), body]);

/** Снимок с телефона: сжатые данные, поворот, место съёмки, миниатюра и ролик в хвосте. */
export function phoneJpeg({ orientation = 6, isLittle = false } = {}) {
  const u16 = (n) => (isLittle ? [n & 255, n >> 8] : [n >> 8, n & 255]);
  const u32 = (n) => (isLittle ? [n, 0, 0, 0] : [0, 0, 0, n]);
  const tiff = [...(isLittle ? [0x49, 0x49] : [0x4d, 0x4d]), ...u16(42), ...u32(8), ...u16(1)];
  const field = [...u16(0x0112), ...u16(3), ...u32(1), ...u16(orientation), 0, 0, ...u32(0)];
  const text = (value) => Buffer.from(value, "latin1");
  return Buffer.concat([
    Buffer.from([0xff, 0xd8]),
    segment(0xe0, Buffer.concat([text("JFIF\0"), Buffer.from([1, 1, 0, 0, 72, 0, 72, 1, 1]), text("abc")])),
    segment(0xe1, Buffer.concat([text("Exif\0\0"), Buffer.from([...tiff, ...field]), text(SECRET)])),
    segment(0xe1, text(`http://ns.adobe.com/xap/1.0/\0${SECRET}`)),
    segment(0xe2, text("ICC_PROFILE\0\u0001\u0001COLORS")),
    segment(0xe2, text(`MPF\0${SECRET}`)),
    segment(0xed, text(`Photoshop 3.0\0${SECRET}`)),
    segment(0xee, text("Adobe\0d\0\0\0\0\u0001")),
    segment(0xfe, text(SECRET)),
    segment(0xdb, Buffer.alloc(65, 1)),
    // Заполнитель перед меткой разрешён форматом
    Buffer.from([0xff]),
    segment(0xda, Buffer.from([1, 1, 0, 0, 63, 0])),
    Buffer.from([11, 0xff, 0, 22, 0xff, 0xd0, 33]),
    segment(0xda, Buffer.from([1, 1, 0, 0, 63, 0])),
    text("PIXELS"),
    Buffer.from([0xff, 0xd9]),
    text(`ftyp${SECRET}`),
  ]);
}

/** Архив с датой, как его пишут программы. `files`: имя и содержимое. */
export function pack(files) {
  const entries = Object.entries(files).map(([name, value]) => [
    name,
    typeof value === "string" ? strToU8(value) : new Uint8Array(value),
  ]);
  return Buffer.from(zipSync(Object.fromEntries(entries), { mtime: new Date(2024, 4, 1), comment: SECRET }));
}

/** Распакованные части. Даты в архиве при этом обязаны быть стёрты. */
export function unpack(bytes) {
  const dates = [];
  for (let at = 0; (at = bytes.indexOf("PK\u0003\u0004", at, "latin1")) >= 0; at += 4) {
    dates.push(bytes.readUInt32LE(at + 10));
  }
  assert.ok(dates.length > 0 && dates.every((date) => date === 0x00210000), "дата в архиве");
  return unzipSync(new Uint8Array(bytes));
}

/** Ищет метки во всём, что можно распаковать. */
export function leaks(bytes, where = "файл") {
  const found = [SECRET, "2024-05-01T10"].filter((mark) => bytes.includes(mark)).map((mark) => `${where}: ${mark}`);
  if (bytes.subarray(0, 2).toString() !== "PK") return found;
  for (const [name, part] of Object.entries(unzipSync(new Uint8Array(bytes)))) found.push(...leaks(Buffer.from(part), name));
  return found;
}

export const partText = (bytes, name) => {
  const part = unpack(bytes)[name];
  return part ? strFromU8(part) : undefined;
};

const relationships = (...links) =>
  `<Relationships xmlns="${PACKAGE}/relationships">${links
    .map(([id, type, target, mode]) =>
      `<Relationship Id="${id}" Type="${type.includes(":") ? type : `${REL}/${type}`}" Target="${target}"${mode ? ` TargetMode="${mode}"` : ""}/>`)
    .join("")}</Relationships>`;
const contentTypes = (...parts) =>
  `<Types xmlns="${PACKAGE}/content-types">${parts.map((part) => `<Override PartName="/${part}" ContentType="x"/>`).join("")}</Types>`;
const PROPERTIES = {
  "docProps/core.xml": `<cp:coreProperties><dc:creator>${SECRET}</dc:creator><dcterms:created>${DATE}</dcterms:created></cp:coreProperties>`,
  "docProps/app.xml": `<Properties><Company>${SECRET}</Company></Properties>`,
  "docProps/thumbnail.jpeg": SECRET,
};
const packageLinks = (main) =>
  relationships(
    ["rId1", "officeDocument", main],
    ["rId2", `${PACKAGE}/relationships/metadata/core-properties`, "docProps/core.xml"],
    ["rId3", "extended-properties", "docProps/app.xml"],
    ["rId4", `${PACKAGE}/relationships/metadata/thumbnail`, "docProps/thumbnail.jpeg"],
  );

export const wordFile = (extra = {}) =>
  pack({
    "[Content_Types].xml": contentTypes("word/document.xml", "word/people.xml", "docProps/core.xml"),
    "_rels/.rels": packageLinks("word/document.xml"),
    ...PROPERTIES,
    "customXml/item1.xml": `<a>${SECRET}</a>`,
    "word/document.xml":
      `<!-- ${SECRET} --><w:document><w:p w:rsidR="00AB12CD" w14:paraId="1"><w:r><w:t>w:author="Иван" остаётся</w:t></w:r>` +
      `<w:ins w:id="1" w:author="${SECRET} Иван" w:date="${DATE}"><w:r><w:t>вставка</w:t></w:r></w:ins>` +
      `<w:del w:id="2" w:author='${SECRET} Ольга' w:date='${DATE}'><w:r><w:delText>удалено</w:delText></w:r></w:del>` +
      `<w:date w:fullDate="2030-01-01T00:00:00Z"/><w:instrText>INCLUDEPICTURE "C:\\\\Users\\\\${SECRET}\\\\a.png"</w:instrText>` +
      `<wp:docPr id="1" name="Рисунок" descr="C:\\Users\\${SECRET}\\дача.jpg"/></w:p></w:document>`,
    "word/comments.xml": `<w:comments><w:comment w:id="1" w:author="${SECRET} Ольга" w:initials="${SECRET}" w:date="${DATE}"><w:t>заметка</w:t></w:comment></w:comments>`,
    "word/people.xml": `<w15:people><w15:person w15:author="${SECRET}"/></w15:people>`,
    "word/settings.xml": `<w:settings><w:attachedTemplate r:id="rId1"/><w:rsids><w:rsidRoot w:val="00AB12CD"/><w:rsid w:val="00AB12CE"/></w:rsids><w:zoom w:percent="100"/></w:settings>`,
    "word/_rels/settings.xml.rels": relationships(["rId1", "attachedTemplate", `file:///C:\\Users\\${SECRET}\\T.dotm`, "External"]),
    "word/_rels/document.xml.rels": relationships(
      ["rId1", "image", "media/image1.jpeg"],
      ["rId2", "http://schemas.microsoft.com/office/2011/relationships/people", "people.xml"],
      ["rId3", "customXml", "../customXml/item1.xml"],
      ["rId4", "hyperlink", `file:///C:\\Users\\${SECRET} S\\план.docx`, "External"],
      ["rId5", "hyperlink", "https://example.com/home/page/a", "External"],
      ["rId6", "settings", "/word/settings.xml"],
    ),
    "word/media/image1.jpeg": phoneJpeg(),
    ...extra,
  });

export const excelFile = (extra = {}) =>
  pack({
    "[Content_Types].xml": contentTypes("xl/workbook.xml"),
    "_rels/.rels": packageLinks("xl/workbook.xml"),
    ...PROPERTIES,
    "xl/workbook.xml": `<workbook><fileSharing userName="${SECRET}"/><mc:AlternateContent><mc:Choice><x15ac:absPath url="C:\\Users\\${SECRET}\\"/></mc:Choice></mc:AlternateContent></workbook>`,
    "xl/styles.xml": '<numFmt numFmtId="1" formatCode="h:\\ mm"/>',
    "xl/tables/table1.xml": '<table displayName="Table1" name="Table1"/>',
    "xl/worksheets/sheet1.xml": '<worksheet><c><f>SUM(Table1[a])</f></c><pageSetup paperSize="9" r:id="rId1"/></worksheet>',
    "xl/worksheets/_rels/sheet1.xml.rels": relationships(["rId1", "printerSettings", "../printerSettings/printerSettings1.bin"], ["rId2", "comments", "../comments1.xml"]),
    "xl/printerSettings/printerSettings1.bin": SECRET,
    "xl/comments1.xml": `<comments><authors><author>${SECRET}</author><author>tc={1}</author><author></author></authors><t>${SECRET}:</t><t xml:space="preserve">заметка</t></comments>`,
    "xl/threadedComments/threadedComment1.xml": `<threadedComment dT="${DATE}" personId="{2}"><text>обсуждение</text></threadedComment>`,
    "xl/persons/person.xml": `<person displayName="${SECRET}" id="{2}" userId="S::${SECRET}@corp.ru" providerId="AD"/>`,
    "xl/pivotCache/pivotCacheDefinition1.xml": `<pivotCacheDefinition refreshedBy="${SECRET}" refreshedDate="45413.4" createdVersion="8"/>`,
    "xl/connections.xml": `<connection sourceFile="C:\\Users\\${SECRET}\\a.mdb"><dbPr connection="User ID=${SECRET}"/></connection>`,
    ...extra,
  });

export const slidesFile = (extra = {}) =>
  pack({
    "[Content_Types].xml": contentTypes("ppt/presentation.xml", "ppt/changesInfos/changesInfo1.xml"),
    "_rels/.rels": packageLinks("ppt/presentation.xml"),
    ...PROPERTIES,
    "ppt/presentation.xml": "<p:presentation/>",
    "ppt/_rels/presentation.xml.rels": relationships(["rId1", "http://schemas.microsoft.com/office/2016/11/relationships/changesInfo", "changesInfos/changesInfo1.xml"], ["rId2", "commentAuthors", "commentAuthors.xml"]),
    "ppt/changesInfos/changesInfo1.xml": `<pc:chgInfo userId="${SECRET}"/>`,
    "ppt/commentAuthors.xml": `<p:cmAuthor id="1" name="${SECRET}" initials="${SECRET}"/>`,
    "ppt/authors.xml": `<p188:author id="{1}" name="${SECRET}" initials="S" userId="${SECRET}" providerId="AD"/>`,
    "ppt/comments/comment1.xml": `<p:cm authorId="1" dt="${DATE}"/><p188:cm id="{1}" created="${DATE}"/><p:hf dt="0"/>`,
    "ppt/embeddings/Microsoft_Excel_Sheet1.xlsx": excelFile(),
    ...extra,
  });

export const openDocument = (extra = {}) =>
  pack({
    mimetype: "application/vnd.oasis.opendocument.text",
    "META-INF/manifest.xml": '<manifest:manifest><manifest:file-entry manifest:full-path="content.xml"/><manifest:file-entry manifest:full-path="meta.xml"/><manifest:file-entry manifest:full-path="Thumbnails/thumbnail.png"/></manifest:manifest>',
    "meta.xml": `<dc:creator>${SECRET}</dc:creator>`,
    "Thumbnails/thumbnail.png": SECRET,
    "content.xml":
      `<!--${SECRET}--><office:annotation><dc:creator>${SECRET}</dc:creator><dc:date>${DATE}</dc:date><meta:creator-initials>${SECRET}</meta:creator-initials><text:p>заметка</text:p></office:annotation>` +
      `<style:text-properties officeooo:rsid="0012AB" fo:color="#000"/><text:p>текст</text:p><text:a xlink:href="file:///home/${SECRET}/план.odt"/>`,
    "settings.xml": `<config:config-item config:name="PrinterName" config:type="string">${SECRET}</config:config-item><config:config-item config:name="ZoomFactor" config:type="short">100</config:config-item>`,
    "Pictures/1.jpg": phoneJpeg(),
    "Configurations2/": "",
    ...extra,
  });

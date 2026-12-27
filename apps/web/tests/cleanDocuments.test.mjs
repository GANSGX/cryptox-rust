// Из документов не должно быть видно, кто, когда и на каком компьютере их делал.
import assert from "node:assert/strict";
import { test } from "vitest";
import {
  excelFile, leaks, openDocument, pack, partText, phoneJpeg, SECRET, slidesFile, unpack, wordFile,
} from "./support/hiddenData.mjs";

const { cleanBytes } = await import("../src/modules/attachments/cleaning/cleanFile.ts");
const clean = async (name, bytes) => {
  const ready = await cleanBytes(name, new Uint8Array(bytes));
  return ready && Buffer.from(ready.buffer, ready.byteOffset, ready.length);
};

test("ни в одном документе не остаётся имён, дат и путей", async () => {
  for (const [name, bytes] of [
    ["a.docx", wordFile()],
    ["a.xlsx", excelFile()],
    ["a.pptx", slidesFile()],
    ["a.odt", openDocument()],
  ]) {
    assert.ok(leaks(bytes).length > 5, `${name}: метки есть в исходном файле`);
    const ready = await clean(name, bytes);
    assert.ok(ready, name);
    assert.deepEqual(leaks(ready), [], name);
    unpack(ready);
  }
});

test("Word: текст, правки и примечания остаются, а люди получают номера", async () => {
  const ready = await clean("a.docx", wordFile());
  const text = partText(ready, "word/document.xml");
  assert.match(text, /<w:ins w:id="1" w:author="Author 1"><w:r><w:t>вставка/);
  assert.match(text, /<w:del w:id="2" w:author='Author 2'><w:r><w:delText>удалено/);
  assert.match(text, /<w:t>w:author="Иван" остаётся<\/w:t>/);
  assert.match(text, /w:fullDate="2030-01-01T00:00:00Z"/);
  assert.match(text, /<w:p w14:paraId="1">/);
  assert.match(text, /INCLUDEPICTURE "a.png"/);
  assert.match(text, /descr="дача.jpg"/);
  assert.match(partText(ready, "word/comments.xml"), /w:author="Author 2" w:initials="A"><w:t>заметка/);
  assert.equal(partText(ready, "word/settings.xml"), '<w:settings><w:zoom w:percent="100"/></w:settings>');
});

test("Word: на выброшенные части ничто не ссылается", async () => {
  const ready = await clean("a.docx", wordFile());
  const names = Object.keys(unpack(ready));
  for (const gone of ["docProps/core.xml", "customXml/item1.xml", "word/people.xml"]) {
    assert.equal(names.includes(gone), false, gone);
  }
  assert.doesNotMatch(partText(ready, "[Content_Types].xml"), /people|docProps/);
  assert.doesNotMatch(partText(ready, "_rels/.rels"), /docProps/);
  assert.doesNotMatch(partText(ready, "word/_rels/settings.xml.rels"), /attachedTemplate/);
  const links = partText(ready, "word/_rels/document.xml.rels");
  assert.doesNotMatch(links, /people|customXml/);
  assert.match(links, /media\/image1\.jpeg/);
  assert.match(links, /Target="план\.docx"/);
  assert.match(links, /https:\/\/example\.com\/home\/page\/a/);
  assert.match(links, /\/word\/settings\.xml/);
});

test("Excel: таблицы, формулы и форматы не страдают", async () => {
  const ready = await clean("a.xlsx", excelFile());
  assert.match(partText(ready, "xl/tables/table1.xml"), /displayName="Table1"/);
  assert.match(partText(ready, "xl/worksheets/sheet1.xml"), /SUM\(Table1\[a\]\).*<pageSetup paperSize="9"\/>/);
  assert.match(partText(ready, "xl/styles.xml"), /formatCode="h:\\ mm"/);
  assert.match(partText(ready, "xl/comments1.xml"), /<author>Author 1<\/author><author>tc=\{1\}<\/author><author><\/author><\/authors><t>Author 1:<\/t><t xml:space="preserve">заметка/);
  assert.match(partText(ready, "xl/persons/person.xml"), /id="\{2\}".*providerId="None"/);
  assert.match(partText(ready, "xl/pivotCache/pivotCacheDefinition1.xml"), /^<pivotCacheDefinition createdVersion="8"\/>$/);
});

test("PowerPoint: даты, без которых файл не откроется, одинаковы у всех", async () => {
  const ready = await clean("a.pptx", slidesFile());
  assert.equal(
    partText(ready, "ppt/comments/comment1.xml"),
    '<p:cm authorId="1"/><p188:cm id="{1}" created="2000-01-01T00:00:00Z"/><p:hf dt="0"/>',
  );
  assert.ok(unpack(ready)["ppt/embeddings/Microsoft_Excel_Sheet1.xlsx"]);
});

test("OpenDocument: содержание остаётся, описание исчезает и из списка частей", async () => {
  const ready = await clean("a.odt", openDocument());
  assert.equal(Object.keys(unpack(ready))[0], "mimetype");
  assert.match(partText(ready, "content.xml"), /<dc:creator>Author 1<\/dc:creator>.*заметка.*fo:color="#000".*текст.*xlink:href="план\.odt"/);
  assert.doesNotMatch(partText(ready, "content.xml"), /rsid/);
  assert.equal((partText(ready, "META-INF/manifest.xml").match(/file-entry/g) ?? []).length, 1);
  assert.match(partText(ready, "settings.xml"), /ZoomFactor/);
});

test("документ-ловушка не подвешивает страницу", async () => {
  const many = (text) => text.repeat(50_000);
  for (const [name, bytes] of [
    ["a.docx", wordFile({ "word/_rels/footer1.xml.rels": many("<Relationship a") })],
    ["a.docx", wordFile({ "[Content_Types].xml": many("<Override a") })],
    ["a.docx", wordFile({ "word/footer1.xml": many("<w:docVars>") })],
    ["a.odt", openDocument({ "META-INF/manifest.xml": many("<manifest:file-entry a") })],
    ["a.odt", openDocument({ "settings.xml": many('<config:config-item config:name="PrinterName">') })],
    ["a.odt", openDocument({ "content.xml": many("<dc:creator>") })],
  ]) {
    const started = performance.now();
    await clean(name, bytes);
    assert.ok(performance.now() - started < 3_000, name);
  }
}, 30_000);

test("документ, который не очистить до конца, не проходит", async () => {
  const ole = Buffer.from([0xd0, 0xcf, 0x11, 0xe0, 0xa1, 0xb1, 0x1a, 0xe1]);
  const utf16 = Buffer.from("\ufeff<a/>", "utf16le");
  for (const [what, name, bytes] of [
    ["макросы", "a.docm", wordFile({ "word/vbaProject.bin": "макрос" })],
    ["старое вложение", "a.docx", wordFile({ "word/embeddings/1.doc": ole })],
    ["другая кодировка", "a.docx", wordFile({ "word/footer1.xml": utf16 })],
    ["битый текст", "a.docx", wordFile({ "word/footer1.xml": Buffer.from([0xff, 0x41]) })],
    ["старый Word", "a.doc", ole],
    ["пароль Word", "a.docx", ole],
    ["RTF", "a.rtf", Buffer.from("{\\rtf1 }")],
    ["пароль LibreOffice", "a.odt", openDocument({ "META-INF/manifest.xml": "<manifest:encryption-data/>" })],
    ["старое вложение LibreOffice", "a.odt", openDocument({ "Object 1": ole })],
    ["Pages", "a.pages", pack({ "Index/Document.iwa": "x" })],
    ["не архив", "a.docx", Buffer.from("PK\u0003\u0004 оборван")],
    ["не документ", "a.docx", Buffer.from("просто текст")],
  ]) {
    assert.equal(await clean(name, bytes), null, what);
  }
});

test("картинки внутри документов тоже чистые", async () => {
  const emf = Buffer.alloc(120, 0);
  emf.writeUInt32LE(1, 0);
  emf.writeUInt32LE(0x464d4520, 40);
  emf.writeUInt32LE(SECRET.length / 2, 60);
  emf.writeUInt32LE(100, 64);
  emf.write(SECRET, 100);
  const ready = await clean("a.docx", wordFile({ "word/media/image2.emf": emf, "word/media/image3.wmf": Buffer.alloc(100, 7), "word/media/4.emf": "мало" }));
  assert.deepEqual(leaks(ready), []);
  const parts = unpack(ready);
  assert.equal(parts["word/media/image2.emf"].length, emf.length);
  assert.equal(parts["word/media/image3.wmf"][0], 7);
  assert.ok(Buffer.from(parts["word/media/image1.jpeg"]).includes("PIXELS"));
  assert.ok(parts["word/media/image1.jpeg"].length < phoneJpeg().length);
});

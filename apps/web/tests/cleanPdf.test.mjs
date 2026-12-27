// PDF хранит автора, даты и даже прежние версии. После очистки остаются только страницы.
import assert from "node:assert/strict";
import { deflateSync } from "fflate";
import {
  PDFArray, PDFDict, PDFDocument, PDFHexString, PDFInvalidObject, PDFName, PDFRawStream, PDFString,
} from "pdf-lib";
import { test } from "vitest";
import { leaks, phoneJpeg, SECRET } from "./support/hiddenData.mjs";

const { cleanBytes } = await import("../src/modules/attachments/cleaning/cleanFile.ts");
const clean = (bytes) => cleanBytes("a.pdf", new Uint8Array(bytes));
const key = (name) => PDFName.of(name);

/** Документ из одной страницы. `edit` дописывает в него что угодно. */
async function pdf(edit = () => {}) {
  const doc = await PDFDocument.create({ updateMetadata: false });
  const page = doc.addPage([200, 200]);
  page.drawText("VISIBLE");
  await doc.flush();
  await edit(doc, page.node, doc.context);
  return Buffer.from(await doc.save({ useObjectStreams: false }));
}

/** Все части документа текстом: строки раскодированы, потоки распакованы. */
async function contentOf(bytes) {
  const { context } = await PDFDocument.load(bytes, { updateMetadata: false });
  const texts = [Object.entries(context.trailerInfo).filter(([, value]) => value).map(String).join()];
  const visit = (item) => {
    if (item instanceof PDFString || item instanceof PDFHexString) texts.push(item.decodeText());
    if (item instanceof PDFName) texts.push(String(item));
    if (item instanceof PDFArray) item.asArray().forEach(visit);
    if (item instanceof PDFDict) item.entries().forEach(([name, value]) => (texts.push(String(name)), visit(value)));
    if (item instanceof PDFRawStream) {
      visit(item.dict);
      texts.push(Buffer.from(item.contents).toString("latin1"));
    }
  };
  for (const [, item] of context.enumerateIndirectObjects()) visit(item);
  return texts.join("\n");
}

const image = (context, filter, data, extra = {}) =>
  context.register(
    PDFRawStream.of(context.obj({ Type: "XObject", Subtype: "Image", Width: 1, Height: 1, Filter: filter, ...extra }), new Uint8Array(data)),
  );
const attach = (node, context, ref) => node.set(key("Picture"), ref ?? context.obj({}));

test("автор, даты, подписи и служебные данные программ исчезают", async () => {
  const text = PDFHexString.fromText(SECRET);
  const source = await pdf((doc, node, context) => {
    doc.setAuthor(SECRET);
    doc.setCreationDate(new Date());
    context.trailerInfo.ID = context.obj([text, text]);
    doc.catalog.set(key("Metadata"), context.register(context.stream(`<xmp>${SECRET}`)));
    node.set(key("PieceInfo"), context.obj({ App: { Private: text } }));
    node.set(key("LastModified"), PDFString.of("D:2024"));
    const note = { Type: "Annot", Subtype: "Text", Rect: [0, 0, 9, 9], T: text, M: text, NM: text, CreationDate: text, Contents: PDFString.of("NOTE") };
    const field = { Subtype: "Widget", Rect: [0, 0, 9, 9], FT: "Sig", T: PDFString.of("FIELD"), V: { Name: text } };
    const link = { Subtype: "Link", Rect: [0, 0, 9, 9], A: { S: "URI", URI: PDFString.of(`file:///C:/Users/${SECRET}/a.html`) } };
    const site = { Subtype: "Link", Rect: [0, 0, 9, 9], A: { S: "URI", URI: PDFString.of("https://example.com/a") } };
    node.set(key("Annots"), context.obj([note, field, link, site].map((item) => context.register(context.obj(item)))));
    // Ни на что не указывающая часть: так остаются прежние версии и удалённые страницы
    context.register(context.obj({ Old: text }));
  });
  assert.ok((await contentOf(source)).includes(SECRET));
  const ready = await clean(source);
  const content = await contentOf(ready);
  assert.doesNotMatch(content, new RegExp(`${SECRET}|Metadata|PieceInfo|LastModified|CreationDate`));
  assert.doesNotMatch(Buffer.from(ready).toString("latin1"), /\/(?:ID|Info)\b/);
  for (const kept of ["NOTE", "FIELD", "a.html", "https://example.com/a", "/Widget"]) assert.ok(content.includes(kept), kept);
  assert.doesNotMatch(content, /\/V\b/);
  assert.equal((await PDFDocument.load(ready)).getPageCount(), 1);
});

test("прежняя версия после правки не остаётся внутри файла", async () => {
  const base = await pdf();
  const number = 1 + Math.max(...[...base.toString("latin1").matchAll(/(\d+) 0 obj/g)].map((found) => Number(found[1])));
  const [root] = /\/Root \d+ 0 R/.exec(base.toString("latin1"));
  const edited = Buffer.concat([base, Buffer.from(`\n${number} 0 obj\n<</Author (${SECRET})>>\nendobj\ntrailer\n<</Size ${number + 1} ${root} /Info ${number} 0 R>>\nstartxref\n0\n%%EOF\n`)]);
  const ready = await clean(edited);
  assert.ok(ready);
  assert.equal((await contentOf(ready)).includes(SECRET), false);
});

test("в картинках внутри PDF нет места съёмки, как бы их ни упаковали", async () => {
  const hex = Buffer.from(`${phoneJpeg().toString("hex")}>`);
  const box = (type, body) => Buffer.concat([Buffer.from([0, 0, 0, body.length + 8]), Buffer.from(type + body, "latin1")]);
  const jp2 = Buffer.concat([box("jP  ", "\r\n"), box("jp2c", "PIXELS"), box("uuid", SECRET), box("xml ", SECRET)]);
  for (const [what, filter, data, extra] of [
    ["просто JPEG", "DCTDecode", phoneJpeg()],
    ["список из одного", ["DCTDecode"], phoneJpeg(), { DecodeParms: [{ ColorTransform: 1 }] }],
    ["ещё раз сжатый", ["ASCIIHexDecode", "DCTDecode"], hex, { DecodeParms: [null, null] }],
    ["JPEG 2000", "JPXDecode", jp2],
    ["поток JPEG 2000 без частей", "JPXDecode", Buffer.from([0xff, 0x4f, 0xff, 0x51, ...Buffer.from("PIXELS")])],
  ]) {
    const source = await pdf((_, node, context) => attach(node, context, image(context, filter, data, extra)));
    const ready = await clean(source);
    assert.ok(ready, what);
    const content = await contentOf(ready);
    assert.equal(content.includes(SECRET), false, what);
    assert.ok(content.includes("PIXELS"), what);
    assert.equal(content.includes("ColorTransform"), what === "список из одного");
  }
});

test("вложенные файлы очищаются, как и сам документ", async () => {
  const file = (bytes) =>
    pdf((_, node, context) => {
      const packed = context.register(
        PDFRawStream.of(
          context.obj({ Type: "EmbeddedFile", Subtype: "image/jpeg", Filter: "FlateDecode", Params: { ModDate: PDFString.of(SECRET) } }),
          Buffer.concat([Buffer.from([0x78, 0x9c]), deflateSync(new Uint8Array(bytes))]),
        ),
      );
      attach(node, context, context.obj({ Type: "Filespec", F: PDFString.of(`C:\\\\Users\\\\${SECRET}\\\\a.jpg`), EF: { F: packed } }));
    });
  const ready = await clean(await file(phoneJpeg()));
  const { context } = await PDFDocument.load(ready);
  const [stream] = context.enumerateIndirectObjects().map(([, item]) => item).filter((item) => item.dict?.get?.(key("Type")) === key("EmbeddedFile"));
  assert.ok(stream);
  assert.equal((await contentOf(ready)).includes(SECRET), false);
  assert.deepEqual(leaks(Buffer.from(ready)), []);
  assert.equal(await clean(await file(Buffer.from("{\\rtf1}"))), null, "вложение не очистить");
});

test("файл под паролем, битый или с испорченной картинкой не проходит", async () => {
  const locked = await pdf((_, __, context) => (context.trailerInfo.Encrypt = context.register(context.obj({ Filter: "Standard" }))));
  const badImage = await pdf((_, node, context) => attach(node, context, image(context, "DCTDecode", Buffer.from("мусор"))));
  const badPart = await pdf((_, node, context) => attach(node, context, context.register(PDFInvalidObject.of(Buffer.from("<<<")))));
  assert.equal(await clean(locked), null);
  assert.equal(await clean(badImage), null);
  assert.equal(await clean(badPart), null);
  assert.equal(await clean(Buffer.from("%PDF-1.7\nпусто")).catch(() => null), null);
});

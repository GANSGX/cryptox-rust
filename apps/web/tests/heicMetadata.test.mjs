// Фото с iPhone, которое браузер не умеет открыть, не должно выдавать место съёмки.
import assert from "node:assert/strict";
import { test } from "vitest";

const { cleanHeic } = await import("../src/modules/attachments/heicMetadata.ts");
const { prepareAttachment, stageAttachmentFile } = await import(
  "../src/modules/attachments/attachmentUtils.ts"
);

/** Картинка 8x8 с EXIF и XMP. AVIF устроен так же, как HEIC, и отличается только сжатием. */
const SAMPLE = Buffer.from(
  [
    "AAAAIGZ0eXBhdmlmAAAAAGF2aWZtaWYxbWlhZk1BMUIAAAF0bWV0YQAAAAAAAAAhaGRscgAAAAAAAAAAcGljdAAAAAAAAAAA",
    "AAAAAAAAAAAOcGl0bQAAAAAAAQAAADppbG9jAAAAAEQAAAMAAQAAAAEAAAIgAAAAJQACAAAAAQAAAZwAAAB0AAMAAAABAAAC",
    "EAAAABAAAABtaWluZgAAAAAAAwAAABppbmZlAgAAAAABAABhdjAxQ29sb3IAAAAAGWluZmUCAAAAAAIAAEV4aWZFeGlmAAAA",
    "ACxpbmZlAgAAAAADAABtaW1lWE1QAGFwcGxpY2F0aW9uL3JkZit4bWwAAAAAKGlyZWYAAAAAAAAADmNkc2MAAgABAAEAAAAO",
    "Y2RzYwADAAEAAQAAAGppcHJwAAAAS2lwY28AAAAUaXNwZQAAAAAAAAAIAAAACAAAABBwaXhpAAAAAAMICAgAAAAMYXYxQ4EA",
    "DAAAAAATY29scm5jbHgAAQANAAaAAAAAF2lwbWEAAAAAAAAAAQABBAECgwQAAACxbWRhdAAAAAZFeGlmAABNTQAqAAAACAAC",
    "AQ8AAgAAAA0AAAAmiCUABAAAAAEAAAA0AAAAAFNFQ1JFVENBTUVSQQAAAAIAAQACAAAAAk4AAAAAAgAFAAAAAwAAAFIAAAAA",
    "AAAANwAAAAEAAAAtAAAAAQAAAgoAAAAZPHg+U0VDUkVUWE1QPC94PhIACggYCL9ogIaDQjIXHEeHhd3TTTTCwAAAkDWOPH6+",
    "DLdoJko=",
  ].join(""),
  "base64",
);

test("EXIF и XMP затираются, остальное не меняется", () => {
  assert.ok(SAMPLE.includes("SECRETCAMERA") && SAMPLE.includes("SECRETXMP"));
  const clean = Buffer.from(cleanHeic(SAMPLE));
  assert.equal(clean.includes("SECRETCAMERA"), false);
  assert.equal(clean.includes("SECRETXMP"), false);
  assert.equal(clean.length, SAMPLE.length);
  // От EXIF остается заголовок с пустым списком полей, иначе фото не откроется
  const tiff = Math.max(SAMPLE.indexOf("II*\0"), SAMPLE.indexOf("MM\0*"));
  assert.deepEqual(clean.subarray(tiff, tiff + 4), SAMPLE.subarray(tiff, tiff + 4));
  assert.equal(clean.subarray(tiff + 4, tiff + 14).reduce((sum, byte) => sum + byte, 0), 8);
  assert.deepEqual(clean.subarray(0, tiff), SAMPLE.subarray(0, tiff));
  assert.ok(SAMPLE.includes("SECRETCAMERA"), "исходный файл не тронут");
});

const u16 = (n) => Buffer.from([n >> 8, n & 255]);
const u32 = (n) => Buffer.concat([u16(n >>> 16), u16(n & 0xffff)]);
const text = (value) => Buffer.from(value, "latin1");
const box = (type, ...parts) => {
  const body = Buffer.concat(parts);
  return Buffer.concat([u32(body.length + 8), text(type), body]);
};
const full = (type, version, ...parts) => box(type, Buffer.from([version, 0, 0, 0]), ...parts);

const PIXELS = text("COMPRESSED-PIXELS");
const GPS = "+55.7558+037.6173/";
const EXIF = Buffer.concat([u32(6), text("Exif\0\0MM\0*"), u32(8), u16(1), Buffer.alloc(16), text(GPS)]);

/** HEIC из двух записей: картинка и то, что в `item`. */
function heic({ item = "Exif", infe = 2, method = 0, data = EXIF, inside = [], property = [] } = {}) {
  const info = (id, version, type) =>
    full("infe", version, u16(id), u16(0), version < 2 ? text("Exif\0") : text(`${type}\0`));
  const at = (id, how, start, size) =>
    Buffer.concat([u16(id), u16(how), u16(0), u16(1), u32(start), u32(size)]);
  const build = (start) =>
    Buffer.concat([
      box("ftyp", text("heic"), u32(0), text("mif1heic")),
      full(
        "meta",
        0,
        full("hdlr", 0, u32(0), text("pict"), Buffer.alloc(13)),
        full("iinf", 0, u16(2), info(1, 2, "hvc1"), info(2, infe, item)),
        full("iloc", 1, u16(0x4400), u16(2), at(1, 0, start, PIXELS.length), at(2, method, start + PIXELS.length, data.length)),
        box("iprp", box("ipco", box("ispe", Buffer.alloc(12)), ...property)),
        ...inside,
      ),
    ]);
  const head = build(0).length + 8;
  // Хвост в хранилище, на который ничто не ссылается
  return Buffer.concat([build(head), box("mdat", PIXELS, data, text(`UNUSED${GPS}`))]);
}

const isClean = (file) => {
  const clean = cleanHeic(file);
  assert.ok(clean, "файл не разобран");
  const bytes = Buffer.from(clean);
  assert.ok(bytes.includes(PIXELS), "картинка пропала");
  return !bytes.includes("55.7558") && !bytes.includes("SOUND");
};

test("вместе с фото не уходит ничего, кроме самой картинки", () => {
  const video = box("mpvd", box("moov", text(GPS)), box("mdat", text("SOUND")));
  const hidden = {
    "ролик «живого» фото": Buffer.concat([heic(), video]),
    "ролик перед картинкой не сдвигает её": heic({ inside: [box("xml ", text(GPS))] }),
    "сведения Samsung": Buffer.concat([heic(), box("sefd", text(GPS))]),
    "хвост не по формату": Buffer.concat([heic(), text(`SEFH${GPS}SEFT`)]),
    "запись неизвестного вида": heic({ item: "abcd", data: text(GPS) }),
    "запись старого вида": heic({ infe: 0, data: text(GPS) }),
    "описание среди свойств": heic({ property: [box("udes", text(GPS))] }),
  };
  for (const [what, file] of Object.entries(hidden)) assert.ok(isClean(file), what);
  const tail = Buffer.concat([heic(), video]);
  assert.equal(cleanHeic(tail).length, heic().length, "пустое место в конце не отправляется");
});

test("запись, которую не найти, не выдаётся за стёртую", () => {
  assert.equal(cleanHeic(heic({ method: 2 })), null);
  assert.equal(cleanHeic(heic({ data: Buffer.alloc(0) })), null);
  assert.equal(cleanHeic(heic({ data: Buffer.alloc(8) })), null);
});

test("чужой или оборванный файл не ломает отправку", () => {
  assert.equal(cleanHeic(SAMPLE.subarray(0, 120)), null);
  assert.equal(cleanHeic(Buffer.from("not a picture at all")), null);
  assert.equal(cleanHeic(Buffer.alloc(0)), null);
});

test("фото и видео, которые не разобрать, не уходят со скрытыми данными молча", async () => {
  for (const [name, type] of [
    ["IMG_1.HEIC", ""],
    ["photo.tiff", "image/tiff"],
    ["clip.mov", "video/quicktime"],
  ]) {
    const file = new File([text(GPS)], name, { type });
    const refused = await stageAttachmentFile(file, false);
    assert.equal(refused.ok, false, name);
    assert.match(refused.reason, /скрытые данные.*«Документ»/);
    const chosen = await stageAttachmentFile(file, true);
    assert.ok(chosen.ok && chosen.item.file === file, "выбор человека уважается");
  }
  const letter = new File(["текст"], "letter.txt", { type: "text/plain" });
  assert.equal((await stageAttachmentFile(letter, false)).item.file, letter);
});

test("фото уходит без EXIF, а выбранное файлом остаётся как было", async () => {
  const photo = new File([SAMPLE], "IMG_1.HEIC");
  const sent = async (asDocument) => {
    const staged = await stageAttachmentFile(photo, asDocument);
    assert.ok(staged.ok);
    assert.equal(staged.item.kind, "document");
    const { file } = await prepareAttachment(staged.item, () => {});
    return Buffer.from(await file.arrayBuffer());
  };
  assert.equal((await sent(false)).includes("SECRETCAMERA"), false);
  assert.ok((await sent(true)).equals(SAMPLE));
});

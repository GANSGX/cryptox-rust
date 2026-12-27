// Всё, что уходит документом, проходит через очистку. Что не очистить, то не уходит.
import assert from "node:assert/strict";
import { zipSync } from "fflate";
import { test } from "vitest";
import { leaks, pack, partText, phoneJpeg, SECRET, unpack, wordFile } from "./support/hiddenData.mjs";

const { cleanBytes, cleanFile } = await import("../src/modules/attachments/cleaning/cleanFile.ts");
const { fileKind } = await import("../src/modules/attachments/cleaning/fileKinds.ts");
const { cleanJpeg } = await import("../src/modules/attachments/cleaning/jpegMetadata.ts");
const { withoutFolders } = await import("../src/modules/attachments/cleaning/xmlEdit.ts");
const { prepareAttachment, stageAttachmentFile } = await import("../src/modules/attachments/attachmentUtils.ts");
const clean = async (name, bytes) => {
  const ready = await cleanBytes(name, new Uint8Array(bytes));
  return ready && Buffer.from(ready.buffer, ready.byteOffset, ready.length);
};

test("из JPEG уходит всё, кроме пикселей, цветов и поворота", () => {
  for (const isLittle of [false, true]) {
    const ready = Buffer.from(cleanJpeg(phoneJpeg({ isLittle })));
    assert.deepEqual(leaks(ready), []);
    for (const kept of ["JFIF", "COLORS", "Adobe", "PIXELS"]) assert.ok(ready.includes(kept), kept);
    assert.equal(ready.includes("abc"), false, "миниатюра");
    assert.deepEqual([...ready.subarray(-2)], [0xff, 0xd9]);
    assert.ok(Buffer.from(cleanJpeg(ready)).equals(ready), "результат сам остаётся верным JPEG");
    const exif = ready.indexOf("Exif");
    assert.equal(ready[exif + 6 + 8 + 2 + 9], 6, "поворот");
  }
  assert.equal(Buffer.from(cleanJpeg(phoneJpeg({ orientation: 1 }))).includes("Exif"), false);
  assert.equal(Buffer.from(cleanJpeg(phoneJpeg({ orientation: 99 }))).includes("Exif"), false);
});

test("повреждённый JPEG не проходит", () => {
  const good = phoneJpeg();
  assert.equal(cleanJpeg(good.subarray(0, 60)), null);
  assert.equal(cleanJpeg(good.subarray(0, good.indexOf("PIXELS"))), null);
  assert.equal(cleanJpeg(Buffer.from([0xff, 0xd8, 0, 0, 0, 0])), null);
  assert.equal(cleanJpeg(Buffer.from([0xff, 0xd8, 0xff, 0xe1, 0, 1, 0, 0])), null);
  assert.equal(cleanJpeg(Buffer.from("не картинка")), null);
  const badExif = Buffer.concat([good.subarray(0, 2), Buffer.from([0xff, 0xe1, 0, 10]), Buffer.from("Exif\0\0MM"), good.subarray(2)]);
  assert.ok(cleanJpeg(badExif), "битый EXIF просто выбрасывается");
});

test("SVG теряет следы редактора, но не рисунок", async () => {
  const picture = `data:image/jpeg;base64,${phoneJpeg().toString("base64")}`;
  const svg = (href) =>
    Buffer.from(
      `<?xml version="1.0"?><!-- ${SECRET} --><svg xmlns="http://www.w3.org/2000/svg" sodipodi:docname="${SECRET}" inkscape:export-filename="/home/${SECRET}/a.png">` +
        `<metadata id="m"><rdf:RDF>${SECRET}</rdf:RDF></metadata><sodipodi:namedview a="${SECRET}"/><rect width="5"/><image xlink:href="${href}"/></svg>`,
    );
  const ready = (await clean("a.svg", svg(picture))).toString();
  assert.equal(ready.includes(SECRET), false);
  assert.match(ready, /^<\?xml version="1\.0"\?><svg xmlns="http:\/\/www\.w3\.org\/2000\/svg"><rect width="5"\/>/);
  const inside = Buffer.from(/base64,([^"]*)/.exec(ready)[1], "base64");
  assert.ok(inside.includes("PIXELS") && !inside.includes(SECRET));
  assert.ok((await clean("a.svg", svg("#shape"))).includes('href="#shape"'));
  assert.equal(await clean("a.svg", svg("data:image/tiff;base64,SUkqAA==")), null);
  assert.equal(await clean("a.svg", svg("data:image/svg+xml,<svg/>")), null);
  assert.equal(await clean("a.svg", svg("data:image/png;base64,%%%")), null);
  assert.equal(await clean("a.svg", Buffer.from([0xff, 0xfe])), null);
});

test("документ-ловушка не подвешивает страницу", async () => {
  const spaces = " ".repeat(100_000);
  for (const trap of [spaces, "<", "<metadata>", "<!--", '<a b="1"', "<metadata a='1' "]) {
    const text = trap === spaces ? `<a b${spaces}c="1"${spaces}!` : trap.repeat(100_000);
    const started = performance.now();
    await clean("a.svg", Buffer.from(`<svg><!-- закрытое примечание -->${text}`));
    assert.ok(performance.now() - started < 3_000, trap.trim() || "пробелы");
  }
}, 30_000);

test("в архиве очищается каждый файл, а следы системы выбрасываются", async () => {
  const source = pack({ "фото/1.jpg": phoneJpeg(), "a.docx": wordFile(), "__MACOSX/._1.jpg": SECRET, "x/.DS_Store": SECRET, "a.txt": "текст" });
  const ready = await clean("архив.zip", source);
  assert.deepEqual(leaks(ready), []);
  assert.deepEqual(Object.keys(unpack(ready)), ["фото/1.jpg", "a.docx", "a.txt"]);
  assert.equal(partText(ready, "a.txt"), "текст");
  assert.equal(await clean("a.zip", pack({ "старый.doc": Buffer.from([0xd0, 0xcf, 0x11, 0xe0]) })), null);
});

test("имена из старых архиваторов читаются, права на запуск остаются", async () => {
  const source = pack({ "aaaa.txt": "1" });
  // «файл» в кодировке DOS, как пишет Windows, без пометки об этом
  const name = Buffer.from([0xe4, 0xa0, 0xa9, 0xab]);
  for (let at = 0; (at = source.indexOf("aaaa", at)) >= 0; at += 4) name.copy(source, at);
  assert.deepEqual(Object.keys(unpack(await clean("a.zip", source))), ["файл.txt"]);
  const run = Buffer.from(zipSync({ "run.sh": [Buffer.from("#!"), { os: 3, attrs: 0o100755 << 16 }], "a.txt": [Buffer.from("a"), { os: 3, attrs: 0o100644 << 16 }] }));
  const ready = await clean("a.zip", run);
  const modes = [];
  for (let at = 0; (at = ready.indexOf("PK\u0001\u0002", at, "latin1")) >= 0; at += 4) modes.push(ready.readUInt32LE(at + 38) >>> 16);
  assert.deepEqual(modes, [0o100755, 0]);
});

test("архив-ловушка и битый архив не проходят, запертый уходит как есть", async () => {
  const source = pack({ "a.txt": "текст".repeat(50) });
  const central = source.indexOf("PK\u0001\u0002", 0, "latin1");
  const end = source.indexOf("PK\u0005\u0006", 0, "latin1");
  const changed = (at, value, size = 2) => {
    const copy = Buffer.from(source);
    copy.writeUIntLE(value, at, size);
    return copy;
  };
  assert.equal(await clean("a.zip", changed(central + 24, 0x7fffffff, 4)), null, "распаковывается в гигабайты");
  assert.equal(await clean("a.zip", changed(end + 10, 30_000)), null, "слишком много файлов");
  assert.equal(await clean("a.zip", changed(central, 0)), null, "нет списка файлов");
  assert.equal(await clean("a.zip", changed(0 + 26, 0xffff)), null, "файл за концом архива");
  assert.equal(await clean("a.zip", changed(central + 42, 1, 4)), null, "файла нет на месте");
  assert.equal(await clean("a.zip", source.subarray(0, 40)), null, "оборван");
  assert.equal(await clean("a.zip", changed(end + 16, 0xffffff, 4)), null, "список за концом архива");
  const locked = changed(central + 8, 1);
  assert.ok((await clean("a.zip", locked)).equals(locked));
  assert.equal(await clean("a.docx", locked), null, "документ под паролем");
  let nested = source;
  for (let i = 0; i < 6; i += 1) nested = pack({ "a.zip": nested });
  assert.equal(await clean("a.zip", nested), null, "архив в архиве");
});

test("программы, книги и простые файлы не меняются ни на байт", async () => {
  for (const [name, bytes] of [
    ["app.apk", pack({ "AndroidManifest.xml": SECRET, "a.jpg": phoneJpeg() })],
    ["модель.usdz", pack({ "a.usda": "1" })],
    ["битый.sketch", Buffer.from("PK\u0003\u0004")],
    ["setup.msi", Buffer.from([0xd0, 0xcf, 0x11, 0xe0])],
    ["a.7z", Buffer.from("7z\xbc\xaf", "latin1")],
    ["a.txt", Buffer.from("текст")],
    ["license.key", Buffer.from("ключ")],
  ]) {
    assert.ok((await clean(name, bytes)).equals(bytes), name);
  }
});

test("вид файла определяется по содержимому, а не по имени", () => {
  const kind = (text, name = "a") => fileKind(Buffer.from(text, "latin1"), name);
  for (const [text, name, expected] of [
    ["\xff\xd8\xff\xe0", "a.txt", "jpeg"],
    ["\x89PNG\r\n\x1a\n", "a", "image"],
    ["RIFF\0\0\0\0WEBPVP8 ", "a", "image"],
    ["\0\0\0\x18ftypheic", "a.jpg", "heic"],
    ["\0\0\0\x18ftypisom", "a", "media"],
    ["\0\0\0\x18ftypcrx ", "a.cr3", "unreadable"],
    ["II*\0", "a", "unreadable"],
    ["RIFF\0\0\0\0AVI ", "a", "unreadable"],
    ["RIFF\0\0\0\0WAVEfmt ", "a", "media"],
    ["ID3\x04", "a", "media"],
    ["OggS", "a", "media"],
    ["\x1a\x45\xdf\xa3", "a", "media"],
    ["PK\x05\x06", "a", "zip"],
    ["\0\0\0\x0cJXL ", "a", "unreadable"],
    ["AC1032", "a", "unreadable"],
    ["\xff\xfb\x90\0", "a.mp3", "media"],
    ["\xff\xfb\x90\0", "a.bin", "plain"],
    ["%PDF-1.7", "a.ai", "unreadable"],
    ["%PDF-1.7", "a", "pdf"],
    ['\xef\xbb\xbf<?xml version="1.0"?>\n<!DOCTYPE svg>\n<svg xmlns="x">', "a.xml", "svg"],
    ["<html><svg></svg></html>", "a.html", "plain"],
    ["мусор", "a.tiff", "unreadable"],
    [`\0\0\0\0G${"\0".repeat(191)}G`, "00001.MTS", "unreadable"],
    ["export {}", "index.mts", "plain"],
    ["L\0\0\0\x01\x14\x02\0", "a", "unreadable"],
  ]) {
    assert.equal(kind(text, name), expected, `${name} ${JSON.stringify(text)}`);
  }
});

test("от пути на чужом компьютере остаётся имя файла, остальное не меняется", () => {
  for (const [text, expected] of [
    ["C:\\Users\\Ivan Petrov\\a.docx", "a.docx"],
    ["file:///C:\\Users\\Ivan\\a.docx", "a.docx"],
    ["file:///home/ivan/a b/c.odt", "c.odt"],
    ["D:/work/a.png", "a.png"],
    ["\\\\SERVER\\share\\a.png", "a.png"],
    ["/Users/ivan/a.png", "a.png"],
    ["http://schemas.openxmlformats.org/a", "http://schemas.openxmlformats.org/a"],
    ["https://site.com/home/ivan/a", "https://site.com/home/ivan/a"],
    ["/word/settings.xml", "/word/settings.xml"],
    ["Итог: 5/6", "Итог: 5/6"],
  ]) {
    assert.equal(withoutFolders(text), expected);
  }
});

test("документ очищается, как бы его ни отправили", async () => {
  const photo = new File([phoneJpeg()], "дача.jpg", { type: "image/jpeg" });
  const staged = await stageAttachmentFile(photo, true);
  assert.ok(staged.ok);
  assert.equal(staged.item.kind, "document");
  // Фото, которое в окне отправки переключили на «файл», ещё не очищено
  for (const file of [staged.item.file, photo]) {
    const ready = await prepareAttachment({ ...staged.item, file }, () => {});
    const bytes = Buffer.from(await ready.file.arrayBuffer());
    assert.equal(ready.file.name, "дача.jpg");
    assert.equal(ready.file.type, "image/jpeg");
    assert.ok(bytes.includes("PIXELS") && !bytes.includes(SECRET));
  }
  const text = new File(["текст"], "a.txt");
  assert.equal(await cleanFile(text), text);
});

test("файл, который не прочитать, не отправляется", async () => {
  const broken = new File(["x"], "a.txt");
  broken.arrayBuffer = () => Promise.reject(new Error("диск"));
  const refused = await stageAttachmentFile(broken, true);
  assert.deepEqual(refused, { ok: false, reason: "Не удалось прочитать «a.txt»" });
  const old = await stageAttachmentFile(new File([Buffer.from("{\\rtf1}")], "письмо.rtf"), true);
  assert.match(old.reason, /«письмо\.rtf».*скрытые данные.*DOCX/);
});

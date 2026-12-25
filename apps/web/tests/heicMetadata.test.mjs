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

test("чужой или оборванный файл не ломает отправку", () => {
  assert.equal(cleanHeic(SAMPLE.subarray(0, 120)), null);
  assert.equal(cleanHeic(Buffer.from("not a picture at all")), null);
  assert.equal(cleanHeic(Buffer.alloc(0)), null);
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

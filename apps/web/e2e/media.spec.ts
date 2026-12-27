import { expect, test } from "./support/test";
import { animatedGif, confirmSending, download, drawImage, pickFiles, withExif } from "./support/files";
import { Person } from "./support/person";
import { leaks, SECRET, wordFile } from "../tests/support/hiddenData.mjs";

const GPS = "55.7539-37.6208";
let anna: Person;
let boris: Person;

test.beforeEach(async ({ browser }) => {
  [anna, boris] = await Person.pair(browser);
});

const dialog = () => anna.page.getByRole("textbox", { name: "Подпись к вложению" });

test("фото доходит без места съёмки, а отправленное файлом не пережимается", async () => {
  const buffer = withExif(await drawImage(anna.page, "image/jpeg", 3_000, 1_500), GPS);
  const photo = { name: "dacha.jpg", mimeType: "image/jpeg", buffer };
  await pickFiles(anna, "Фото или видео", [photo]);
  await dialog().fill("Наша дача");
  await confirmSending(anna);

  await boris.openChat(anna);
  await expect(boris.message("Наша дача")).toBeVisible();
  await boris.page.getByRole("button", { name: /^Открыть фото|photo\.jpg/ }).first().click();
  const received = await download(boris.page, "Скачать");
  expect(received.includes(GPS)).toBe(false);
  expect(received.length).toBeLessThan(buffer.length * 2);
  const sizeOf = (photoBytes: Buffer) =>
    boris.page.evaluate(async (data) => {
      const bitmap = await createImageBitmap(new Blob([new Uint8Array(data)]));
      return [bitmap.width, bitmap.height];
    }, [...photoBytes]);
  expect(await sizeOf(received)).toEqual([2_560, 1_280]);
  await boris.page.keyboard.press("Escape");
  await expect(boris.page.getByRole("button", { name: "Закрыть просмотр" })).toHaveCount(0);

  await pickFiles(anna, "Фото или видео", [photo]);
  await anna.page.getByRole("button", { name: "Как файл" }).click();
  await anna.page.getByRole("button", { name: "Как фото" }).click();
  await anna.page.getByRole("button", { name: "Как файл" }).click();
  await confirmSending(anna);
  const original = await download(boris.page, "Скачать файл dacha.jpg");
  expect(original.includes(GPS)).toBe(false);
  expect(await sizeOf(original)).toEqual([3_000, 1_500]);
});

test("небольшой снимок экрана и гифка не пережимаются", async () => {
  const png = await drawImage(anna.page, "image/png", 300, 200);
  await pickFiles(anna, "Фото или видео", [
    { name: "screen.png", mimeType: "image/png", buffer: png },
    { name: "cat.gif", mimeType: "image/gif", buffer: animatedGif() },
  ]);
  await expect(anna.page.getByText(/ещё 1/)).toBeVisible();
  await confirmSending(anna);
  await confirmSending(anna);
  await boris.openChat(anna);
  for (const name of ["photo.png", "photo.gif"]) {
    await boris.page.getByRole("button", { name: new RegExp(name) }).first().click();
    await expect(boris.page.getByRole("button", { name: "Закрыть", exact: true })).toBeVisible();
    const received = await download(boris.page, "Скачать");
    expect(received.subarray(0, 3).toString("latin1")).toBe(name.endsWith("png") ? "\x89PN" : "GIF");
    await boris.page.getByRole("button", { name: "Закрыть", exact: true }).click();
  }
});

test("файл можно перетащить или вставить, а передумав, отменить", async () => {
  const { page } = anna;
  const dispatch = (types: string[], text = "привет") =>
    page.evaluate(
      ([names, content]) => {
        const data = new DataTransfer();
        data.items.add(new File([content], "zametka.txt", { type: "text/plain" }));
        for (const name of names) {
          const event =
            name === "paste"
              ? new ClipboardEvent(name, { clipboardData: data, bubbles: true })
              : new DragEvent(name, { dataTransfer: data, bubbles: true, cancelable: true });
          document.body.dispatchEvent(event);
        }
      },
      [types, text] as const,
    );
  const overlay = page.getByText("Отпустите, чтобы отправить файл");
  await dispatch(["dragenter", "dragover"]);
  await expect(overlay).toBeVisible();
  await dispatch(["dragleave"]);
  await expect(overlay).toHaveCount(0);

  await dispatch(["dragenter", "drop"]);
  await expect(dialog()).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(dialog()).toHaveCount(0);
  await dispatch(["paste"]);
  await page.getByRole("button", { name: "Отмена" }).last().click();
  await expect(dialog()).toHaveCount(0);
  await dispatch(["paste"], "");
  await expect(page.getByText("Файл «zametka.txt» пустой")).toBeVisible();

  await dispatch(["paste"]);
  await confirmSending(anna);
  await boris.openChat(anna);
  const received = await download(boris.page, "Скачать файл zametka.txt");
  expect(received.toString()).toBe("привет");
});

test("слишком большой файл не отправляется", async () => {
  const huge = { name: "disk.iso", mimeType: "application/zip" };
  await anna.page.evaluate(({ name, mimeType }) => {
    const data = new DataTransfer();
    data.items.add(new File([new Uint8Array(50 * 1024 * 1024 + 1)], name, { type: mimeType }));
    window.dispatchEvent(new DragEvent("drop", { dataTransfer: data }));
  }, huge);
  await expect(anna.page.getByText("Файл «disk.iso» больше 50 МБ")).toBeVisible();
  await expect(dialog()).toHaveCount(0);
});

test("обрыв во время отправки не оставляет половину файла", async () => {
  const letter = { name: "pismo.txt", mimeType: "text/plain", buffer: Buffer.alloc(400_000, "а") };
  await pickFiles(anna, "Документ", [letter]);
  await anna.context.setOffline(true);
  await confirmSending(anna);
  await expect(anna.page.getByText(/Нет связи|не удалось|недоступен/i).first()).toBeVisible();
  await anna.context.setOffline(false);
  await expect(anna.page.getByRole("button", { name: /pismo\.txt/ })).toHaveCount(0);
  await pickFiles(anna, "Документ", [letter]);
  await confirmSending(anna);
  await boris.openChat(anna);
  const received = await download(boris.page, "Скачать файл pismo.txt");
  expect(received.equals(letter.buffer)).toBe(true);
});

test("фото и документ Word уходят файлами без места съёмки и автора", async () => {
  const photo = withExif(await drawImage(anna.page, "image/jpeg", 40, 30), SECRET);
  const report = wordFile();
  const files = [
    { name: "dacha.jpg", mimeType: "image/jpeg", buffer: photo },
    { name: "otchet.docx", mimeType: "application/octet-stream", buffer: report },
  ];
  for (const file of files) {
    expect(leaks(file.buffer).length).toBeGreaterThan(0);
    await pickFiles(anna, "Документ", [file]);
    await confirmSending(anna);
    await boris.openChat(anna);
    const received = await download(boris.page, `Скачать файл ${file.name}`);
    expect(leaks(received)).toEqual([]);
  }
});

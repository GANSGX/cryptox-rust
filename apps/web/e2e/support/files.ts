import { expect, type Page } from "@playwright/test";
import type { Person } from "./person";

export interface TestFile {
  name: string;
  mimeType: string;
  buffer: Buffer;
}

/** Рисует картинку в самом браузере: так не нужны готовые файлы в репозитории. */
export async function drawImage(page: Page, mimeType: string, width: number, height: number) {
  const encoded = await page.evaluate(
    ([type, w, h]) => {
      const canvas = document.createElement("canvas");
      [canvas.width, canvas.height] = [w, h];
      const ctx = canvas.getContext("2d")!;
      const gradient = ctx.createLinearGradient(0, 0, w, h);
      gradient.addColorStop(0, "#f60");
      gradient.addColorStop(1, "#06f");
      ctx.fillStyle = gradient;
      ctx.fillRect(0, 0, w, h);
      return canvas.toDataURL(type).split(",")[1];
    },
    [mimeType, width, height] as const,
  );
  return Buffer.from(encoded, "base64");
}

/** Добавляет в JPEG раздел с EXIF, где телефоны хранят место съёмки. */
export function withExif(jpeg: Buffer, secret: string): Buffer {
  const body = Buffer.from(`Exif\0\0${secret}`);
  const head = Buffer.from([0xff, 0xe1, 0, 0]);
  head.writeUInt16BE(body.length + 2, 2);
  return Buffer.concat([jpeg.subarray(0, 2), head, body, jpeg.subarray(2)]);
}

/** Гифка из двух кадров в один пиксель. */
export function animatedGif(): Buffer {
  const frame = "21f90400320000002c000000000100010000020244010 0".replaceAll(" ", "");
  return Buffer.from(
    `47494638396101000100800000ff66000066ff21ff0b4e45545343415045322e300301000000${frame}${frame}3b`,
    "hex",
  );
}

export async function pickFiles(person: Person, item: string, files: TestFile[]): Promise<void> {
  const { page } = person;
  await page.getByRole("button", { name: "Прикрепить файл" }).click();
  const chooser = page.waitForEvent("filechooser");
  await page.getByRole("menuitem", { name: item }).click();
  await (await chooser).setFiles(files);
}

/** Окно прошлого файла ещё исчезает, поэтому сначала ждём, пока останется одно. */
export async function confirmSending(person: Person): Promise<void> {
  const button = person.page.getByRole("button", { name: "Отправить", exact: true });
  await expect(button).toHaveCount(1);
  await button.click();
}

/** Скачивает файл кнопкой и возвращает его содержимое. */
export async function download(page: Page, button: string | RegExp): Promise<Buffer> {
  const event = page.waitForEvent("download");
  const found = page.getByRole("button", { name: button }).or(page.getByRole("link", { name: button }));
  await found.first().click();
  const chunks: Buffer[] = [];
  for await (const chunk of await (await event).createReadStream()) chunks.push(chunk as Buffer);
  const content = Buffer.concat(chunks);
  expect(content.length).toBeGreaterThan(0);
  return content;
}

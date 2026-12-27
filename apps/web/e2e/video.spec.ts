import { expect, test } from "./support/test";
import { confirmSending, download, pickFiles } from "./support/files";
import { Person } from "./support/person";

let anna: Person;
let boris: Person;

test.beforeEach(async ({ browser }) => {
  [anna, boris] = await Person.pair(browser);
});

/** Записывает ролик из мигающего холста, при желании со звуком. */
async function film(person: Person, seconds: number, withSound: boolean): Promise<Buffer> {
  const encoded = await person.page.evaluate(
    async ([length, hasSound]) => {
      const canvas = document.createElement("canvas");
      [canvas.width, canvas.height] = [320, 240];
      const ctx = canvas.getContext("2d")!;
      const timer = setInterval(() => {
        ctx.fillStyle = `hsl(${performance.now() % 360} 80% 50%)`;
        ctx.fillRect(0, 0, 320, 240);
      }, 30);
      const stream = canvas.captureStream(30);
      const audio = new AudioContext();
      if (hasSound) {
        const [tone, out] = [audio.createOscillator(), audio.createMediaStreamDestination()];
        tone.connect(out);
        tone.start();
        stream.addTrack(out.stream.getAudioTracks()[0]);
      }
      const recorder = new MediaRecorder(stream, { mimeType: "video/webm" });
      const parts: Blob[] = [];
      const stopped = new Promise((resolve) => (recorder.onstop = resolve));
      // На занятой машине кадры начинаются не сразу, поэтому время идёт с первых данных
      const started = new Promise<void>((resolve) => {
        recorder.ondataavailable = ({ data }) => {
          parts.push(data);
          if (data.size > 0) resolve();
        };
      });
      recorder.start(100);
      await started;
      await new Promise((resolve) => setTimeout(resolve, length * 1_000));
      recorder.stop();
      await stopped;
      clearInterval(timer);
      await audio.close();
      const bytes = new Uint8Array(await new Blob(parts).arrayBuffer());
      let text = "";
      for (const byte of bytes) text += String.fromCharCode(byte);
      return btoa(text);
    },
    [seconds, withSound] as const,
  );
  return Buffer.from(encoded, "base64");
}

const webm = (buffer: Buffer) => ({ name: "otpusk.webm", mimeType: "video/webm", buffer });

test("видео превращается в MP4 и играет в своём плеере", async () => {
  await pickFiles(anna, "Фото или видео", [webm(await film(anna, 6, true))]);
  await anna.page.getByRole("textbox", { name: "Подпись к вложению" }).fill("Отпуск");
  await confirmSending(anna);
  await boris.openChat(anna);
  await expect(boris.message("Отпуск")).toBeVisible();
  await boris.page.getByRole("button", { name: /video\.mp4/ }).first().click();

  const { page } = boris;
  const video = page.locator("video").last();
  const state = () =>
    video.evaluate((el: HTMLVideoElement) => ({ paused: el.paused, time: el.currentTime, volume: el.muted ? 0 : el.volume }));
  await expect.poll(async () => (await state()).time).toBeGreaterThan(0);
  await page.keyboard.press("k");
  await expect.poll(async () => (await state()).paused).toBe(true);
  const before = (await state()).time;
  await page.keyboard.press("ArrowLeft");
  await expect.poll(async () => (await state()).time).toBeLessThanOrEqual(before);
  await page.keyboard.press("ArrowRight");
  await page.keyboard.press("ArrowDown");
  await expect.poll(async () => (await state()).volume).toBeLessThan(1);
  await page.keyboard.press("ArrowUp");
  await page.keyboard.press("m");
  await expect.poll(async () => (await state()).volume).toBe(0);
  await page.getByRole("button", { name: "Включить звук" }).last().click();
  await expect.poll(async () => (await state()).volume).toBeGreaterThan(0);
  await page.getByLabel("Перемотка").last().fill("1");
  await expect.poll(async () => (await state()).time).toBeCloseTo(1, 0);
  // Пока ползунок держат, ролик молчит, а кадр меняется. Отпустили, и он играет дальше
  const seek = page.getByLabel("Перемотка").last();
  const box = await seek.boundingBox();
  if (!box) throw new Error("ползунка нет на экране");
  const y = box.y + box.height / 2;
  if ((await state()).paused) await page.keyboard.press("k");
  await expect.poll(async () => (await state()).paused).toBe(false);
  await page.mouse.move(box.x + box.width * 0.2, y);
  await page.mouse.down();
  for (const place of [0.5, 0.3]) {
    await page.mouse.move(box.x + box.width * place, y);
    await page.waitForTimeout(100);
    expect((await state()).paused).toBe(true);
    await expect(page.getByRole("button", { name: "Пауза" }).last()).toBeVisible();
  }
  const chosen = (await state()).time;
  expect(chosen).toBeGreaterThan(1);
  await page.mouse.up();
  await expect.poll(async () => (await state()).paused).toBe(false);
  expect((await state()).time).toBeGreaterThanOrEqual(chosen);
  // Довели до конца: ролик закончился, а не пошёл сначала
  await page.mouse.move(box.x + box.width * 0.5, y);
  await page.mouse.down();
  await page.mouse.move(box.x + box.width + 40, y);
  await page.mouse.up();
  await expect.poll(async () => (await state()).paused).toBe(true);
  expect((await state()).time).toBeGreaterThan(chosen);
  await page.getByRole("button", { name: "На весь экран" }).last().click();
  await expect.poll(() => page.evaluate(() => document.fullscreenElement !== null)).toBe(true);
  await page.keyboard.press("f");
  await expect.poll(() => page.evaluate(() => document.fullscreenElement !== null)).toBe(false);

  const received = await download(page, "Скачать");
  expect(received.subarray(4, 8).toString()).toBe("ftyp");
});

test("ролик без звука крутится по кругу, как гифка", async () => {
  await pickFiles(anna, "Фото или видео", [webm(await film(anna, 2, false))]);
  await expect(anna.page.locator("form video")).toBeVisible();
  await confirmSending(anna);
  await boris.openChat(anna);
  const looping = boris.page.locator("[data-msg-short] video").first();
  await expect(looping).toBeVisible();
  await expect.poll(() => looping.evaluate((el: HTMLVideoElement) => el.loop && !el.paused)).toBe(true);
});

test("видео, которое не разобрать, уходит только через «Документ»", async () => {
  const broken = webm(Buffer.from("это не видео"));
  await pickFiles(anna, "Фото или видео", [broken]);
  await expect(anna.page.getByText(/otpusk\.webm.*скрытые данные.*«Документ»/)).toBeVisible();
  await expect(anna.page.getByRole("button", { name: "Отправить", exact: true })).toHaveCount(0);
  await pickFiles(anna, "Документ", [broken]);
  await confirmSending(anna);
  await boris.openChat(anna);
  const received = await download(boris.page, "Скачать файл otpusk.webm");
  expect(received.equals(broken.buffer)).toBe(true);
});

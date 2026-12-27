import type { Locator, Page } from "@playwright/test";
import { ClientWireOp } from "../src/lib/proto/wireTypes";
import { breakRequests } from "./support/network";
import { Person } from "./support/person";
import { expect, test } from "./support/test";

// Подменить микрофон умеет только Chromium
test.skip(({ browserName }) => browserName !== "chromium", "нужен поддельный микрофон");

let anna: Person;
let boris: Person;

test.beforeEach(async ({ browser }) => {
  [anna, boris] = await Person.pair(browser);
});

const button = (person: Person, name: string | RegExp) =>
  person.page.getByRole("button", { name, exact: typeof name === "string" });
const play = (person: Person) => button(person, "Воспроизвести голосовое сообщение");

async function record(person: Person, ms: number): Promise<void> {
  await button(person, "Записать голосовое сообщение").click();
  await expect(button(person, "Приостановить запись")).toBeVisible();
  await person.page.waitForTimeout(ms);
}

test("голосовое записывается с паузой и звучит у собеседника", async () => {
  await boris.preferLight();
  await boris.page.reload();
  await Person.greet(anna, boris);
  await record(anna, 3_000);
  await expect(boris.page.getByText(/записывает/i).first()).toBeVisible();

  await button(anna, "Приостановить запись").click();
  await button(anna, "Прослушать").click();
  await button(anna, "Пауза превью").click();
  const preview = anna.page.locator("canvas").last();
  await preview.dragTo(preview, { sourcePosition: { x: 20, y: 8 }, targetPosition: { x: 90, y: 8 } });
  await button(anna, "Прослушать").click();
  // Запись доиграла сама
  await expect(button(anna, "Прослушать")).toBeVisible();
  await button(anna, "Продолжить запись").click();
  await anna.page.waitForTimeout(600);
  await button(anna, "Отправить сообщение").click();

  await expect(play(boris)).toBeVisible();
  await expect(boris.page.getByTitle("Не прослушано")).toBeVisible();
  await play(boris).click();
  await expect(button(boris, "Закрыть плеер")).toBeVisible();
  await expect(boris.page.getByTitle("Не прослушано")).toHaveCount(0);
});

/** Анна присылает два голосовых, у Бориса открыт чат с ними. */
async function receiveTwo(ms: number): Promise<void> {
  for (let sent = 0; sent < 2; sent += 1) {
    await record(anna, ms);
    await button(anna, "Отправить сообщение").click();
    await expect(button(anna, "Записать голосовое сообщение")).toBeVisible();
  }
  await boris.openChat(anna);
  await expect(play(boris)).toHaveCount(2);
}

/** Медленное устройство: браузер начинает играть не сразу. */
const slowDownSound = (page: Page, delay: number) =>
  page.evaluate((ms) => {
    const start = HTMLMediaElement.prototype.play;
    HTMLMediaElement.prototype.play = async function () {
      const started = start.call(this);
      await new Promise((resolve) => setTimeout(resolve, ms));
      return started;
    };
  }, delay);

test("пауза работает, даже если звук ещё запускается", async () => {
  await receiveTwo(3_000);
  await play(boris).first().click();
  const pause = boris.page.locator("[data-msg-short]").getByRole("button", { name: "Пауза" });
  await expect(pause).toBeVisible();
  await slowDownSound(boris.page, 700);
  await button(boris, "Следующее голосовое").click();
  await expect(button(boris, "Следующее голосовое")).toBeDisabled();
  await pause.click();
  await boris.page.waitForTimeout(1_000);
  await expect(pause).toHaveCount(0);
});

test("плеер переключает голосовые, скорость и громкость", async () => {
  await receiveTwo(6_000);
  await play(boris).first().click();
  await button(boris, "Следующее голосовое").click();
  await expect(button(boris, "Следующее голосовое")).toBeDisabled();
  await button(boris, "Предыдущее голосовое").click();
  await expect(button(boris, "Предыдущее голосовое")).toBeDisabled();
  const pause = boris.page.locator("[data-msg-short]").getByRole("button", { name: "Пауза" });
  await pause.click();
  await expect(pause).toHaveCount(0);
  await play(boris).first().click();
  await expect(pause).toBeVisible();
  // Дальше третьей секунды «Предыдущее» возвращает в начало этого же
  await button(boris, "Следующее голосовое").click();
  await boris.page.waitForTimeout(3_000);
  await button(boris, "Предыдущее голосовое").click();
  await expect(button(boris, "Следующее голосовое")).toBeDisabled();
  // Своя запись останавливает чужой голос, чтобы он не попал в микрофон
  await record(boris, 300);
  await expect(pause).toHaveCount(0);
  await button(boris, "Удалить голосовое сообщение").click();
  await play(boris).first().click();
  const speed = button(boris, "Скорость воспроизведения");
  for (const shown of ["1.5X", "2X", "1X"]) {
    await speed.click();
    await expect(speed).toHaveText(shown);
  }
  // Верхний плеер останавливает и продолжает, а по названию ведёт к самому сообщению
  const topPause = button(boris, "Пауза").first();
  await topPause.click();
  await expect(pause).toHaveCount(0);
  await button(boris, "Воспроизвести").click();
  await expect(pause).toBeVisible();
  await button(boris, new RegExp(`${anna.displayName}.*(Сегодня|Голосовое)`)).first().click();
  await expect(pause).toBeInViewport();
  await button(boris, "Выключить звук").click();
  await button(boris, "Включить звук").click();
  const volume = boris.page.getByLabel("Громкость");
  await volume.fill("0.3");
  await expect(volume).toHaveValue("0.3");

  await boris.page.getByRole("slider", { name: "Перемотать голосовое сообщение" }).click();
  const position = boris.page.getByLabel("Позиция голосового сообщения").first();
  await position.focus();
  await position.press("ArrowRight");
  await position.press("ArrowLeft");
  await position.click();
  await button(boris, "Закрыть плеер").click();
  await expect(speed).toHaveCount(0);
});

/** Следит, что и с какого места звучит на странице, и умеет вести мышью по полоске. */
async function listenTo(page: Page) {
  await page.evaluate(() => {
    const shared = window as unknown as { voices: Set<HTMLMediaElement> };
    shared.voices = new Set();
    const start = HTMLMediaElement.prototype.play;
    HTMLMediaElement.prototype.play = function () {
      shared.voices.add(this);
      return start.call(this);
    };
  });
  /** Где сейчас звучит, в секундах. Пусто, если тихо. */
  const sounding = () =>
    page.evaluate(() =>
      [...(window as unknown as { voices: Set<HTMLMediaElement> }).voices]
        .filter((voice) => !voice.paused)
        .map((voice) => voice.currentTime),
    );
  const expectSoundFrom = async (from: number, to: number) => {
    await expect.poll(async () => (await sounding()).length).toBe(1);
    const [second] = await sounding();
    expect(second).toBeGreaterThan(from);
    expect(second).toBeLessThan(to);
  };
  /** Ведёт мышью по полоске и проверяет, что ни на одном месте ничего не звучит. */
  const drag = async (slider: Locator, places: number[]) => {
    const box = await slider.boundingBox();
    if (!box) throw new Error("полоски нет на экране");
    const y = box.y + box.height / 2;
    await page.mouse.move(box.x + box.width * places[0], y);
    await page.mouse.down();
    for (const place of places) {
      await page.mouse.move(box.x + box.width * place, y);
      await page.waitForTimeout(80);
      expect(await sounding()).toEqual([]);
      await expect(slider).toHaveAttribute("aria-valuenow", new RegExp(`^${Math.round(place * 100)}$`));
    }
  };
  return { sounding, expectSoundFrom, drag };
}

test("при перемотке тихо, а звук идёт с места, где отпустили", async () => {
  await receiveTwo(6_000);
  const { page } = boris;
  const { sounding, expectSoundFrom, drag } = await listenTo(page);
  const top = page.getByRole("slider", { name: "Перемотать голосовое сообщение" });
  const inMessage = page.getByRole("slider", { name: "Позиция голосового сообщения" });

  await play(boris).first().click();
  await expect.poll(async () => (await sounding()).length).toBe(1);
  await drag(top, [0.8, 0.3, 0.5]);
  await page.mouse.up();
  await expectSoundFrom(2, 5);

  await drag(inMessage.first(), [0.7, 0.1]);
  await page.mouse.up();
  await expectSoundFrom(0.3, 2.5);

  // Другое голосовое: первое замолкает сразу, второе звучит, когда отпустили
  await drag(inMessage.last(), [0.2, 0.5]);
  await page.mouse.up();
  await expectSoundFrom(2, 5);

  // На паузе перемотка только меняет место
  await button(boris, "Пауза").first().click();
  await drag(top, [0.2]);
  await page.mouse.up();
  await page.waitForTimeout(300);
  expect(await sounding()).toEqual([]);

  // Отпустили в самом конце: голосовое закончилось, а не пошло сначала
  await button(boris, "Воспроизвести").click();
  await expect.poll(async () => (await sounding()).length).toBe(1);
  await drag(top, [0.9, 1]);
  await page.mouse.up();
  await expect(button(boris, "Закрыть плеер")).toHaveCount(0);
});

test("свою запись до отправки тоже можно перемотать молча", async () => {
  const { page } = anna;
  const { sounding, expectSoundFrom, drag } = await listenTo(page);
  await record(anna, 6_000);
  await button(anna, "Приостановить запись").click();
  const slider = page.getByRole("slider", { name: "Позиция записи" });
  // Место выбрали раньше, чем нажали «Прослушать»
  await drag(slider, [0.5]);
  await page.mouse.up();
  await button(anna, "Прослушать").click();
  await expectSoundFrom(2, 5);
  await drag(slider, [0.8, 0.1]);
  await page.mouse.up();
  await expectSoundFrom(0.3, 2.5);
  await button(anna, "Пауза превью").click();
  await drag(slider, [0.4]);
  await page.mouse.up();
  await page.waitForTimeout(300);
  expect(await sounding()).toEqual([]);
});

test("запись перематывается, даже если звук ещё запускается", async () => {
  const { page } = anna;
  const { expectSoundFrom, drag } = await listenTo(page);
  await record(anna, 6_000);
  await button(anna, "Приостановить запись").click();
  await slowDownSound(page, 2_000);
  await button(anna, "Прослушать").click();
  await drag(page.getByRole("slider", { name: "Позиция записи" }), [0.4]);
  await page.mouse.up();
  await expectSoundFrom(1.5, 4.5);
});

test("после первого голосового само включается следующее", async () => {
  for (const ms of [900, 900]) {
    await record(anna, ms);
    await button(anna, "Отправить сообщение").click();
    await expect(button(anna, "Записать голосовое сообщение")).toBeVisible();
  }
  await boris.openChat(anna);
  await expect(play(boris)).toHaveCount(2);
  await play(boris).first().click();
  await expect(boris.page.getByTitle("Не прослушано")).toHaveCount(0);
  // Последнее закончилось, плеер закрылся сам
  await expect(button(boris, "Закрыть плеер")).toHaveCount(0);
});

test("отменённая запись никому не уходит", async () => {
  await record(anna, 700);
  await button(anna, "Удалить голосовое сообщение").click();
  await expect(anna.messageInput).toBeVisible();
  await anna.send("Лучше напишу");
  await boris.openChat(anna);
  await expect(boris.message("Лучше напишу")).toBeVisible();
  await expect(play(boris)).toHaveCount(0);
});

test("без доступа к микрофону приложение объясняет, что делать", async () => {
  for (const [error, text] of [
    ["NotAllowedError", "Разрешите доступ к микрофону в настройках браузера"],
    ["NotFoundError", "Микрофон не найден"],
    ["AbortError", "Не удалось начать запись"],
  ]) {
    await anna.page.evaluate((name) => {
      navigator.mediaDevices.getUserMedia = () => Promise.reject(new DOMException("", name));
    }, error);
    await button(anna, "Записать голосовое сообщение").click();
    await expect(anna.page.getByText(text)).toBeVisible();
  }
});

test("микрофон не остаётся включённым, если запись не началась", async ({ browser }) => {
  const vera = await Person.register(browser, "Вера");
  const { page } = anna;
  await anna.openChat(vera);
  await anna.openChat(boris);
  await page.evaluate(() => {
    const shared = window as unknown as { streams: MediaStream[]; allow: () => void };
    shared.streams = [];
    const ask = navigator.mediaDevices.getUserMedia.bind(navigator.mediaDevices);
    navigator.mediaDevices.getUserMedia = async (constraints) => {
      const stream = await ask(constraints);
      shared.streams.push(stream);
      // Человек думает над запросом браузера
      await new Promise<void>((resolve) => (shared.allow = resolve));
      return stream;
    };
  });
  const asked = (count: number) =>
    expect.poll(() => page.evaluate(() => (window as unknown as { streams: unknown[] }).streams.length)).toBe(count);
  const allow = () => page.evaluate(() => (window as unknown as { allow: () => void }).allow());
  const isMicrophoneOn = () =>
    page.evaluate(() =>
      (window as unknown as { streams: MediaStream[] }).streams.some((stream) =>
        stream.getTracks().some((track) => track.readyState === "live"),
      ),
    );

  // Разрешил, когда уже ушёл в другой чат
  await button(anna, "Записать голосовое сообщение").click();
  await asked(1);
  expect(await isMicrophoneOn()).toBe(true);
  await anna.openChat(vera);
  await allow();
  await expect.poll(isMicrophoneOn).toBe(false);
  await expect(button(anna, "Приостановить запись")).toHaveCount(0);

  // Разрешил, а браузер записывать не умеет
  await page.evaluate(() => {
    window.MediaRecorder = class {
      static isTypeSupported = () => false;
      constructor() {
        throw new Error("не поддерживается");
      }
    } as unknown as typeof MediaRecorder;
  });
  await button(anna, "Записать голосовое сообщение").click();
  await asked(2);
  await allow();
  await expect(page.getByText("Не удалось начать запись")).toBeVisible();
  await expect.poll(isMicrophoneOn).toBe(false);
});

test("сбой загрузки, перемотка до запуска и удаление играющего голосового", async () => {
  await record(anna, 4_000);
  await button(anna, "Отправить сообщение").click();
  await expect(button(anna, "Записать голосовое сообщение")).toBeVisible();
  const repair = await breakRequests(boris.page, ClientWireOp.FetchMediaChunks);
  await boris.openChat(anna);
  await play(boris).click();
  await expect(boris.page.getByText(/Нет связи с сервером/).first()).toBeVisible();
  await expect(button(boris, "Закрыть плеер")).toHaveCount(0);
  await repair();

  // Нажатие на середину дорожки сразу начинает оттуда
  const track = boris.page.locator("[data-msg-short] canvas").first();
  await track.click();
  await expect(button(boris, "Закрыть плеер")).toBeVisible();
  await boris.page.locator("[data-msg-short]").first().click({ button: "right", position: { x: 5, y: 5 } });
  await expect(button(boris, "Копировать текст")).toHaveCount(0);
  await button(boris, "Удалить").click();
  await boris.confirmDelete();
  await expect(button(boris, "Закрыть плеер")).toHaveCount(0);
  await expect(play(boris)).toHaveCount(0);
});

test("переход в другой чат прерывает запись, а сбой отправки виден", async ({ browser }) => {
  const vera = await Person.register(browser, "Вера");
  await record(anna, 500);
  await anna.openChat(vera);
  await expect(button(anna, "Приостановить запись")).toHaveCount(0);
  await expect(play(anna)).toHaveCount(0);

  const repair = await breakRequests(anna.page, ClientWireOp.UploadMediaChunk);
  await record(anna, 700);
  await button(anna, "Отправить сообщение").click();
  await expect(anna.page.getByText(/Нет связи|Не удалось отправить/).first()).toBeVisible({ timeout: 30_000 });
  await expect(play(anna)).toHaveCount(0);
  await repair();
  await anna.page.evaluate(() => {
    Object.defineProperty(navigator, "mediaDevices", { value: undefined });
  });
  await button(anna, "Записать голосовое сообщение").click();
  await expect(anna.page.getByText("Запись голоса доступна только по HTTPS")).toBeVisible();
});

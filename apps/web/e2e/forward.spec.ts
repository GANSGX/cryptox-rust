import { expect, test } from "./support/test";
import { confirmSending, download, pickFiles } from "./support/files";
import { breakRequests } from "./support/network";
import { ClientWireOp } from "../src/lib/proto/wireTypes";
import { Person } from "./support/person";
import { leaks, wordFile } from "../tests/support/hiddenData.mjs";

let anna: Person;
let boris: Person;
let vera: Person;

test.beforeEach(async ({ browser }) => {
  [[anna, boris], vera] = await Promise.all([
    Person.pair(browser),
    Person.register(browser, "Вера"),
  ]);
  await anna.send("Встреча в шесть");
  await boris.openChat(anna);
  await expect(boris.message("Встреча в шесть")).toBeVisible();
  await boris.openChat(vera);
  await boris.send("Привет, Вера");
  await boris.openChat(anna);
});

const picker = (person: Person) => person.page.getByRole("dialog", { name: "Переслать" });
const sendButton = (person: Person) =>
  person.page.getByRole("button", { name: "Отправить сообщение" });

/** Пересылает сообщение, подписанное `text`, и останавливается в выбранном чате. */
async function forward(person: Person, text: string, chat: string): Promise<void> {
  await person.openMessageMenu(text, "Переслать");
  await picker(person).getByRole("button", { name: chat }).click();
  await expect(picker(person)).toHaveCount(0);
}

test("пересланное сообщение приходит с именем автора и своим текстом", async () => {
  await boris.openMessageMenu("Встреча в шесть", "Переслать");
  const search = picker(boris).getByRole("textbox", { name: "Кому переслать" });
  await search.fill("никого");
  await expect(picker(boris).getByText("Ничего не найдено")).toBeVisible();
  await search.fill("вера");
  await picker(boris).getByRole("button", { name: vera.displayName }).click();
  await expect(boris.page.getByText(`Переслать сообщение от ${anna.displayName}`)).toBeVisible();
  await boris.messageInput.fill("Пойдёшь с нами?");
  await sendButton(boris).click();
  await expect(boris.page.getByText("Переслать сообщение от")).toHaveCount(0);

  await vera.openChat(boris);
  const received = vera.message("Встреча в шесть");
  await expect(received).toContainText(`Переслано от ${anna.displayName}`);
  const texts = await vera.page.locator("[data-msg-short]").allInnerTexts();
  const indexOf = (part: string) => texts.findIndex((text) => text.includes(part));
  expect(indexOf("Пойдёшь с нами?")).toBeLessThan(indexOf("Встреча в шесть"));

  // Чужие слова нельзя поправить, а при новой пересылке автор прежний
  await boris.message("Встреча в шесть").getByText("Встреча в шесть").click({ button: "right" });
  await expect(boris.page.getByRole("button", { name: "Переслать", exact: true })).toBeVisible();
  await expect(boris.page.getByRole("button", { name: "Изменить", exact: true })).toHaveCount(0);
  await boris.page.keyboard.press("Escape");
  await forward(vera, "Встреча в шесть", "Избранное");
  await vera.page.locator("aside").getByRole("button", { name: "Избранное" }).click();
  await expect(vera.message("Встреча в шесть")).toContainText(`Переслано от ${anna.displayName}`);
});

test("своё сообщение подписано настоящим именем, а от пересылки можно отказаться", async () => {
  const { page } = anna;
  await forward(anna, "Встреча в шесть", "Избранное");
  await expect(page.getByRole("status")).toHaveText("Переслано в «Избранное»");
  await page.locator("aside").getByRole("button", { name: "Избранное" }).click();
  await expect(anna.message("Встреча в шесть")).toContainText(`Переслано от ${anna.displayName}`);

  await anna.openMessageMenu("Встреча в шесть", "Переслать");
  await page.keyboard.press("Escape");
  await expect(picker(anna)).toHaveCount(0);

  await anna.openChat(boris);
  await forward(anna, "Встреча в шесть", boris.displayName);
  await expect(page.getByText("Переслать своё сообщение")).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(page.getByText("Переслать своё сообщение")).toHaveCount(0);
  await expect(sendButton(anna)).toHaveCount(0);

  // Ответ заменяет пересылку, которая ждала отправки
  await forward(anna, "Встреча в шесть", boris.displayName);
  await anna.openMessageMenu("Встреча в шесть", "Ответить");
  await expect(page.getByText("В ответ Вы")).toBeVisible();
  await page.getByRole("button", { name: "Отменить действие" }).click();
  await forward(anna, "Встреча в шесть", boris.displayName);
  await page.getByRole("button", { name: "Отменить действие" }).click();
  await expect(sendButton(anna)).toHaveCount(0);
  await expect(anna.message("Встреча в шесть")).toHaveCount(1);
});

test("копия документа чистая и не зависит от исходного сообщения", async () => {
  const report = wordFile();
  expect(leaks(report).length).toBeGreaterThan(0);
  const type = "application/vnd.openxmlformats-officedocument.wordprocessingml.document";
  await pickFiles(anna, "Документ", [{ name: "отчёт.docx", mimeType: type, buffer: report }]);
  await anna.page.getByRole("textbox", { name: "Подпись к вложению" }).fill("Черновик");
  await confirmSending(anna);
  await expect(boris.message("Черновик")).toBeVisible();
  await forward(boris, "Черновик", vera.displayName);
  await sendButton(boris).click();
  await vera.openChat(boris);
  await expect(vera.message("Черновик")).toContainText(`Переслано от ${anna.displayName}`);

  await anna.openMessageMenu("Черновик", "Удалить");
  await anna.confirmDelete();
  await boris.openChat(anna);
  await expect(boris.message("Черновик")).toHaveCount(0);
  const copy = await download(vera.page, "Скачать файл отчёт.docx");
  expect(leaks(copy)).toEqual([]);
});

test("если файл не скачался, пересылка не теряется молча", async () => {
  const text = { name: "zametki.txt", mimeType: "text/plain", buffer: Buffer.from("план") };
  await pickFiles(anna, "Документ", [text]);
  await anna.page.getByRole("textbox", { name: "Подпись к вложению" }).fill("План");
  await confirmSending(anna);
  await expect(boris.message("План")).toBeVisible();
  const repair = await breakRequests(boris.page, ClientWireOp.UploadMediaChunk);
  await forward(boris, "План", "Избранное");
  await expect(boris.page.getByRole("alert")).toBeVisible({ timeout: 40_000 });
  await repair();
  await forward(boris, "План", "Избранное");
  await expect(boris.page.getByRole("status")).toHaveText("Переслано в «Избранное»");

  const unsent = await breakRequests(boris.page, ClientWireOp.SendChatMessage);
  await forward(boris, "Встреча в шесть", "Избранное");
  await expect(boris.page.getByRole("alert")).toBeVisible({ timeout: 40_000 });
  await unsent();
  await boris.page.locator("aside").getByRole("button", { name: "Избранное" }).click();
  await expect(boris.message("План")).toHaveCount(1);
  await expect(boris.message("Встреча в шесть")).toHaveCount(0);
});

test("пересланное голосовое звучит у нового получателя", async ({ browserName }) => {
  test.skip(browserName !== "chromium", "нужен поддельный микрофон");
  const button = (person: Person, name: string) =>
    person.page.getByRole("button", { name, exact: true });
  await button(anna, "Записать голосовое сообщение").click();
  await expect(button(anna, "Приостановить запись")).toBeVisible();
  await anna.page.waitForTimeout(1_500);
  await button(anna, "Отправить сообщение").click();
  await expect(button(boris, "Воспроизвести голосовое сообщение")).toBeVisible();
  await boris.page
    .locator("[data-msg-short]")
    .filter({ has: button(boris, "Воспроизвести голосовое сообщение") })
    .click({ button: "right", position: { x: 5, y: 5 } });
  await button(boris, "Переслать").click();
  await picker(boris).getByRole("button", { name: vera.displayName }).click();
  await expect(boris.page.getByText(`Переслать сообщение от ${anna.displayName}`)).toBeVisible();
  await sendButton(boris).click();

  await vera.openChat(boris);
  await expect(vera.page.getByText(`Переслано от ${anna.displayName}`)).toBeVisible();
  await button(vera, "Воспроизвести голосовое сообщение").click();
  await expect(button(vera, "Закрыть плеер")).toBeVisible();
  await expect(vera.page.getByTitle("Не прослушано")).toHaveCount(0);
});

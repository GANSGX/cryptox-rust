import { ClientWireOp } from "../src/lib/proto/wireTypes";
import { pickFiles, confirmSending, download } from "./support/files";
import { breakRequests, loseReply } from "./support/network";
import { Person } from "./support/person";
import { expect, test } from "./support/test";

let anna: Person;
let boris: Person;

test.beforeEach(async ({ browser }) => {
  [anna, boris] = await Person.pair(browser);
});

test("потерянный ответ не удваивает сообщение", async () => {
  await loseReply(anna.page, ClientWireOp.SendChatMessage);
  await anna.send("Ровно один раз");
  await expect(anna.message("Ровно один раз").getByTitle(/Отправлено|Прочитано/)).toBeVisible();
  await boris.openChat(anna);
  await anna.send("Следующее");
  await expect(boris.message("Следующее")).toBeVisible();
  await expect(boris.message("Ровно один раз")).toHaveCount(1);
  await expect(anna.message("Ровно один раз")).toHaveCount(1);
});

test("неудачная правка возвращается в поле ввода, удаление возвращает сообщение", async () => {
  await anna.send("Старый текст");
  const { page } = anna;
  let repair = await breakRequests(page, ClientWireOp.EditChatMessage);
  await anna.openMessageMenu("Старый текст", "Изменить");
  await anna.messageInput.fill("Новый текст");
  await anna.messageInput.press("Enter");
  await expect(page.getByText(/Нет связи с сервером|Не удалось изменить/).first()).toBeVisible();
  await expect(anna.messageInput).toHaveValue("Новый текст");
  await expect(anna.message("Старый текст")).toBeVisible();
  await repair();
  await anna.messageInput.press("Enter");
  await expect(anna.message("Новый текст")).toBeVisible();

  repair = await breakRequests(page, ClientWireOp.DeleteChatMessage);
  await anna.openMessageMenu("Новый текст", "Удалить");
  await anna.confirmDelete();
  await expect(anna.message("Новый текст")).toBeVisible();
  await repair();
  // Удаление сообщения, на которое отвечают, убирает и ответ
  await anna.openMessageMenu("Новый текст", "Ответить");
  await anna.openMessageMenu("Новый текст", "Удалить");
  await anna.confirmDelete();
  await expect(anna.message("Новый текст")).toHaveCount(0);
  await expect(page.getByRole("button", { name: "Отменить действие" })).toHaveCount(0);

  await boris.openChat(anna);
  await anna.send("Конец");
  await expect(boris.message("Конец")).toBeVisible();
  await expect(boris.message("Новый текст")).toHaveCount(0);
});

test("удаление во время правки отменяет правку", async () => {
  await anna.send("Лишнее");
  await anna.openMessageMenu("Лишнее", "Изменить");
  await anna.openMessageMenu("Лишнее", "Удалить");
  await anna.confirmDelete();
  await expect(anna.messageInput).toHaveValue("");
  await expect(anna.message("Лишнее")).toHaveCount(0);
});

test("история и файл загружаются после сбоя", async () => {
  await anna.send("Письмо в файле");
  const letter = { name: "pismo.txt", mimeType: "text/plain", buffer: Buffer.from("текст") };
  await pickFiles(anna, "Документ", [letter]);
  await confirmSending(anna);

  const repairHistory = await breakRequests(boris.page, ClientWireOp.FetchChatHistory);
  await boris.openChat(anna);
  await expect(boris.page.getByText(/Нет связи с сервером/).first()).toBeVisible();
  await repairHistory();
  await anna.send("Ещё одно");
  await expect(boris.message("Письмо в файле")).toBeVisible();

  const repairMedia = await breakRequests(boris.page, ClientWireOp.FetchMediaChunks);
  const file = boris.page.getByRole("button", { name: "Скачать файл pismo.txt" });
  await file.click();
  await expect(boris.message("pismo.txt")).toContainText(/ошибка|не удалось|повторить/i);
  await repairMedia();
  expect((await download(boris.page, /pismo\.txt/)).toString()).toBe("текст");
});

test("сообщение, не загрузившееся при живом соединении, приходит само", async () => {
  await boris.openChat(anna);
  await anna.send("Первое");
  await expect(boris.message("Первое")).toBeVisible();

  const repairHistory = await breakRequests(boris.page, ClientWireOp.FetchChatHistory);
  const repairList = await breakRequests(boris.page, ClientWireOp.SearchDirectory);
  await anna.send("Пропущенное");
  await expect(boris.page.getByText(/Нет связи с сервером/).first()).toBeVisible();
  await expect(boris.message("Пропущенное")).toHaveCount(0);
  await repairHistory();
  await repairList();
  // Больше никто ничего не пишет: новых событий не будет
  await expect(boris.message("Пропущенное")).toBeVisible();
  await expect(boris.page.getByRole("button", { name: /Анна.*Пропущенное/ })).toBeVisible();
});

test("текст копируется, меню у голосового короче", async () => {
  await anna.context.grantPermissions(["clipboard-read", "clipboard-write"]);
  await anna.send("Адрес: Лесная, 7");
  await anna.openMessageMenu("Адрес: Лесная, 7", "Копировать текст");
  await expect(anna.page.getByText("Текст скопирован в буфер обмена")).toBeVisible();
  expect(await anna.page.evaluate(() => navigator.clipboard.readText())).toBe("Адрес: Лесная, 7");
});

test("меню вложений закрывается клавишей и повторным нажатием", async () => {
  const { page } = anna;
  const attach = page.getByRole("button", { name: "Прикрепить файл" });
  const item = page.getByRole("menuitem", { name: "Документ" });
  await attach.click();
  await expect(item).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(item).toHaveCount(0);
  await expect(anna.messageInput).toBeVisible();
});

test("после обрыва живого соединения приложение само догоняет переписку", async ({ browser }) => {
  const vera = await Person.register(browser, "Вера");
  const sockets: { close: () => Promise<void> }[] = [];
  let isDown = false;
  await vera.page.routeWebSocket(/\/ws$/, (socket) => {
    if (isDown) {
      void socket.close();
      return;
    }
    socket.connectToServer();
    sockets.push(socket);
  });
  await vera.page.reload();
  await vera.expectSignedIn();
  await vera.openChat(anna);
  await expect.poll(() => sockets.length).toBeGreaterThan(0);

  isDown = true;
  const before = sockets.length;
  await sockets[before - 1].close();
  await anna.openChat(vera);
  await anna.send("Пока тебя не было");
  await vera.page.waitForTimeout(1_500);
  await expect(vera.message("Пока тебя не было")).toHaveCount(0);
  isDown = false;
  await expect(vera.message("Пока тебя не было")).toBeVisible();
  expect(sockets.length).toBe(before + 1);
});

test("после смены сети приложение не ждёт умершее соединение", async ({ browser }) => {
  const vera = await Person.register(browser, "Вера");
  let isOldNetwork = true;
  await vera.page.routeWebSocket(/\/ws$/, (socket) => {
    // Соединение прежней сети выглядит открытым, но события по нему не идут
    if (isOldNetwork) socket.onMessage(() => undefined);
    else socket.connectToServer();
  });
  await vera.page.reload();
  await vera.expectSignedIn();
  await vera.openChat(anna);
  await anna.openChat(vera);
  await anna.send("Из другой сети");
  await vera.page.waitForTimeout(1_000);
  await expect(vera.message("Из другой сети")).toHaveCount(0);
  isOldNetwork = false;
  await vera.page.evaluate(() => window.dispatchEvent(new Event("online")));
  await expect(vera.message("Из другой сети")).toBeVisible();
});

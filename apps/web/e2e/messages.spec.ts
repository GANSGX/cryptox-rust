import { expect, test } from "./support/test";
import { Person } from "./support/person";

let anna: Person;
let boris: Person;

test.beforeEach(async ({ browser }) => {
  [anna, boris] = await Person.pair(browser);
});

test("ответ показывает исходное сообщение и ведёт к нему", async () => {
  await anna.send("Во сколько встреча?");
  await boris.openChat(anna);
  await boris.openMessageMenu("Во сколько встреча?", "Ответить");
  await boris.send("В семь вечера");
  const reply = anna.message("В семь вечера");
  await expect(reply).toContainText("Во сколько встреча?");
  await anna.sendMany(30, (index) => `строка ${index}`);
  await reply.getByText("Во сколько встреча?").click();
  await expect(anna.message("Во сколько встреча?").first()).toBeInViewport();
});

test("Escape закрывает слои по одному и отменяет правку", async () => {
  await anna.send("Исходный текст");
  const { page } = anna;
  const menuItem = page.getByRole("button", { name: "Ответить", exact: true });
  await anna.message("Исходный текст").getByText("Исходный текст").click({ button: "right" });
  await expect(menuItem).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(menuItem).toHaveCount(0);

  await anna.openMessageMenu("Исходный текст", "Удалить");
  await expect(page.getByRole("dialog", { name: "Удалить сообщение?" })).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(page.getByRole("dialog", { name: "Удалить сообщение?" })).toHaveCount(0);

  await anna.openMessageMenu("Исходный текст", "Изменить");
  await expect(anna.messageInput).toHaveValue("Исходный текст");
  await page.keyboard.press("Escape");
  await expect(anna.messageInput).toHaveValue("");

  await anna.openMessageMenu("Исходный текст", "Ответить");
  await page.getByRole("button", { name: "Отменить действие" }).click();
  await anna.openMessageMenu("Исходный текст", "Ответить");
  await page.keyboard.press("Escape");
  await expect(page.getByRole("button", { name: "Отменить действие" })).toHaveCount(0);

  await page.getByRole("button", { name: "Поиск в чате" }).click();
  await page.getByRole("textbox", { name: "Поиск по сообщениям" }).fill("исходный");
  await expect(page.getByRole("button", { name: /Исходный текст/ }).last()).toBeVisible();
  await page.keyboard.press("Escape");
  await page.keyboard.press("Escape");
  await expect(page.getByRole("textbox", { name: "Поиск по сообщениям" })).toHaveCount(0);
  await expect(anna.message("Исходный текст")).toHaveCount(1);
});

test("удалённое только у себя остаётся у собеседника", async () => {
  await anna.send("Черновая мысль");
  await boris.openChat(anna);
  await anna.openMessageMenu("Черновая мысль", "Удалить");
  await anna.page.getByRole("checkbox", { name: /у собеседника/ }).uncheck();
  await anna.confirmDelete();
  await expect(anna.message("Черновая мысль")).toHaveCount(0);
  await anna.send("Чистовая мысль");
  await expect(boris.message("Чистовая мысль")).toBeVisible();
  await expect(boris.message("Черновая мысль")).toBeVisible();
});

test("черновик остаётся в своём чате", async ({ browser }) => {
  const vera = await Person.register(browser, "Вера");
  await anna.messageInput.fill("не дописала Борису");
  await anna.openChat(vera);
  await expect(anna.messageInput).toHaveValue("");
  await anna.openChat(boris);
  await expect(anna.messageInput).toHaveValue("не дописала Борису");
});

test("без сети текст не теряется, а после неё чат догоняет пропущенное", async () => {
  await boris.openChat(anna);
  await anna.send("До обрыва");
  await expect(boris.message("До обрыва")).toBeVisible();

  await anna.context.setOffline(true);
  await anna.messageInput.fill("Сквозь обрыв");
  await anna.messageInput.press("Enter");
  await expect(anna.messageInput).toHaveValue("Сквозь обрыв");
  await boris.send("Ты где?");
  await anna.context.setOffline(false);
  await expect(anna.message("Ты где?")).toBeVisible();
  await anna.messageInput.press("Enter");
  await expect(boris.message("Сквозь обрыв")).toHaveCount(1);
});

test("новое сообщение не сбивает чтение старых", async () => {
  await anna.sendMany(40, (index) => `история ${index}`);
  await anna.message("история 39").hover();
  await anna.page.mouse.wheel(0, -1_500);
  const down = anna.page.getByRole("button", { name: "Прокрутить вниз" });
  await expect(down).toBeVisible();
  await boris.openChat(anna);
  await boris.send("Отвечаю");
  await expect(down).toContainText("1");
  await expect(anna.message("Отвечаю")).not.toBeInViewport();
  await down.click();
  await expect(anna.message("Отвечаю")).toBeInViewport();
});

test("собеседник виден в сети, пока печатает и пока открыт чат", async () => {
  // Часы Бориса стоят: для приложения он печатает в тот же миг, что и отправил сообщение
  await boris.page.clock.setFixedTime(new Date());
  await Person.greet(anna, boris);
  await boris.messageInput.pressSequentially("печатаю", { delay: 60 });
  await expect(anna.page.getByText(/печатает/).first()).toBeVisible();
  await boris.send("готово");
  await expect(anna.message("готово")).toBeVisible();
  await expect(boris.page.getByTitle("Прочитано").first()).toBeVisible();
});

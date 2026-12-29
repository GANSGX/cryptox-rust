import { expect, test } from "./support/test";
import { ClientWireOp } from "../src/lib/proto/wireTypes";
import { breakRequests, changeReplies } from "./support/network";
import { paleText } from "./support/paleText";
import { Person } from "./support/person";

const row = (person: Person) => person.page.locator("aside").getByRole("button", { name: "CryptoX" });
const chat = (person: Person) => person.page.getByRole("region", { name: "CryptoX", exact: true });
const card = (person: Person, index = 0) => chat(person).getByRole("article").nth(index);

test("хозяин узнаёт о чужом входе и завершает его из чата", async ({ browser }) => {
  const [anna, boris] = await Person.pair(browser);
  await anna.send("Привет");
  await expect(row(anna)).toHaveCount(0);

  const thief = await anna.enterElsewhere();
  await expect(row(anna)).toContainText("Новый вход в аккаунт");
  await expect(row(anna)).toContainText("1");
  // Вход новее переписки, поэтому чат стоит первым
  await expect(anna.page.locator("aside").getByRole("button", { name: /CryptoX|Борис/ }).first()).toContainText("CryptoX");

  // Вор видит уведомление о себе, но ответить на него не может
  await row(thief).click();
  await expect(card(thief)).toContainText("Это устройство");
  await expect(chat(thief).getByRole("button")).toHaveCount(0);

  await row(anna).click();
  await expect(card(anna)).toContainText(/Chrome \d+, (Windows|Linux|Mac)/);
  await expect(card(anna)).toContainText("Локальная сеть");
  await expect(card(anna)).toContainText("Сегодня в");
  await expect(chat(anna)).toContainText("Сюда нельзя писать");
  await expect(anna.messageInput).toHaveCount(0);
  await card(anna).getByRole("button", { name: "Завершить вход" }).click();
  await expect(card(anna)).toContainText("Вход завершён");
  await expect(card(anna).getByRole("button")).toHaveCount(0);
  await expect(thief.page.getByRole("button", { name: "Войти" })).toBeVisible();

  await anna.openChat(boris);
  await expect(chat(anna)).toHaveCount(0);
  await expect(anna.message("Привет")).toBeVisible();
});

test("«Это я» убирает кнопки и значок на всех устройствах", async ({ browser }) => {
  const anna = await Person.register(browser, "Анна");
  const laptop = await anna.enterElsewhere();
  await row(anna).click();
  const confirm = card(anna).getByRole("button", { name: "Это я" });

  const restore = await breakRequests(anna.page, ClientWireOp.ConfirmLogin);
  await confirm.click();
  await expect(card(anna).getByRole("alert")).toContainText("Нет связи");
  await restore();
  await confirm.click();
  await expect(card(anna)).toContainText("Вы подтвердили");
  await expect(card(anna).getByRole("button")).toHaveCount(0);

  // Подтверждённому устройству доверяют: оно само отвечает на следующий вход
  const phone = await anna.enterElsewhere();
  await expect(row(laptop)).toContainText("1");
  await row(laptop).click();
  await expect(card(laptop)).toContainText("Вы подтвердили");
  await card(laptop, 1).getByRole("button", { name: "Это я" }).click();
  await expect(card(anna, 1)).toContainText("Вы подтвердили");
  await row(phone).click();
  await expect(card(phone, 1)).toContainText("Вы подтвердили");
});

test("прочитанное не возвращается, а чат находится поиском", async ({ browser }) => {
  const anna = await Person.register(browser, "Анна");
  const { page } = anna;
  await anna.enterElsewhere();
  await expect(row(anna)).toContainText(/1$/);
  await row(anna).click();
  await expect(card(anna)).toBeVisible();
  await page.reload();
  await expect(row(anna)).toContainText("Новый вход в аккаунт");
  await expect(row(anna)).not.toContainText(/аккаунт1$/);

  const search = page.getByRole("textbox", { name: "Поиск" });
  await search.fill("crypt");
  await expect(row(anna)).toBeVisible();
  await search.fill("никого");
  await expect(row(anna)).toHaveCount(0);
});

test("место входа видно в обеих темах вместе со ссылкой на базу", async ({ browser }) => {
  const anna = await Person.register(browser, "Анна");
  const { page } = anna;
  await changeReplies(page, ClientWireOp.FetchLoginNotices, (reply) => {
    for (const notice of reply.login_notices) {
      Object.assign(notice, { is_local: false, is_vpn: true, country: "NL" });
    }
    reply.place_source = "db-ip.com";
  });
  await anna.enterElsewhere();
  await row(anna).click();
  await expect(card(anna)).toContainText("Нидерланды, похоже на VPN");
  await expect(chat(anna).getByRole("link", { name: "db-ip.com" })).toBeVisible();
  expect(await paleText(page)).toEqual([]);
  await page.getByRole("button", { name: "Меню" }).click();
  await page.getByRole("switch", { name: "Тёмная тема" }).click();
  await expect(page.locator("html")).not.toHaveClass(/theme-wave-active/);
  expect(await paleText(page)).toEqual([]);
});

test("назваться мессенджером нельзя", async ({ browser }) => {
  const anna = await Person.register(browser, "Анна");
  await anna.openSettings("Профиль");
  await anna.page.getByLabel("Имя").fill("Поддержка CryptоX");
  await anna.page.getByRole("button", { name: "Сохранить" }).click();
  await expect(anna.page.getByRole("alert")).toHaveText("Это имя занято самим мессенджером");
});

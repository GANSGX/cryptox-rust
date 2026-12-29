import { expect, test } from "./support/test";
import { ClientWireOp } from "../src/lib/proto/wireTypes";
import { changeReplies, loseReply } from "./support/network";
import { paleText } from "./support/paleText";
import { newPassword, Person } from "./support/person";

const press = (person: Person, name: string) =>
  person.page.getByRole("button", { name, exact: true }).click();
const screen = (person: Person, name: string) =>
  person.page.getByRole("region", { name, exact: true });

test("меню открывает настройки, меняет тему и закрывается по одному слою", async ({ browser }) => {
  const anna = await Person.register(browser, "Анна");
  const { page } = anna;
  const theme = page.getByRole("switch", { name: "Тёмная тема" });

  await press(anna, "Меню");
  await expect(page.getByText(`@${anna.username}`)).toBeVisible();
  await expect(theme).toBeChecked();
  await page.keyboard.press("Escape");
  await expect(theme).toBeHidden();
  await press(anna, "Меню");
  await page.mouse.click(900, 400);
  await expect(theme).toBeHidden();

  await press(anna, "Меню");
  await theme.click();
  await expect(page.locator("html")).toHaveAttribute("data-theme", "light");
  await expect(page.locator("html")).not.toHaveClass(/theme-wave-active/);
  expect(await paleText(page)).toEqual([]);
  await press(anna, "Настройки");
  for (const section of ["Профиль", "Пароль", "Устройства"]) {
    await page.getByRole("button", { name: section }).click();
    await expect(screen(anna, section)).toBeVisible();
    await expect(screen(anna, "Настройки")).toBeHidden();
    expect(await paleText(page)).toEqual([]);
    await page.keyboard.press("Escape");
    await expect(screen(anna, "Настройки")).toBeVisible();
  }
  await screen(anna, "Настройки").getByRole("button", { name: "Назад" }).click();
  await page.getByRole("textbox", { name: "Поиск" }).fill("никого");
  await page.reload();
  await expect(page.locator("html")).toHaveAttribute("data-theme", "light");
});

test("новое имя сразу видят собеседник и другое устройство", async ({ browser }) => {
  const [anna, boris] = await Person.pair(browser);
  await anna.send("Привет");
  await boris.openChat(anna);
  const laptop = await anna.enterElsewhere();

  await press(anna, "Меню");
  await anna.page.getByRole("button", { name: `@${anna.username}` }).click();
  const profile = screen(anna, "Профиль");
  const save = profile.getByRole("button", { name: "Сохранить" });
  await expect(profile.getByLabel("Имя")).toHaveValue(anna.displayName);
  await expect(save).toBeDisabled();
  await profile.getByLabel("Имя").fill("Ан\u202Eна");
  await save.click();
  await expect(profile.getByRole("alert")).toHaveText("В имени есть недопустимые символы");
  const renamed = `Анна Новая ${anna.username}`;
  await profile.getByLabel("Имя").fill(renamed);
  await save.click();
  await expect(screen(anna, "Настройки").getByText(renamed)).toBeVisible();

  await expect(boris.page.getByRole("button", { name: renamed }).first()).toBeVisible();
  await press(laptop, "Меню");
  await expect(laptop.page.getByRole("button", { name: renamed })).toBeVisible();
});

test("хозяин завершает чужой вход, а новое устройство его выгнать не может", async ({ browser }) => {
  const anna = await Person.register(browser, "Анна");
  await anna.openSettings("Устройства");
  const list = screen(anna, "Устройства").getByRole("listitem");
  await expect(list).toHaveCount(1);
  await expect(list.first()).toContainText("В сети");
  await expect(list.first()).toContainText("Локальная сеть");
  await expect(anna.page.getByRole("button", { name: "Завершить все другие" })).toBeHidden();

  // Список обновляется сам, как только кто-то вошёл
  const thief = await anna.enterElsewhere();
  await expect(list).toHaveCount(2);
  await expect(list.nth(1)).toContainText(/Chrome \d+, (Windows|Linux|Mac)/);
  await expect(list.nth(1)).toContainText("В сети");

  await thief.openSettings("Устройства");
  await expect(screen(thief, "Устройства").getByRole("listitem")).toHaveCount(2);
  await expect(thief.page.getByRole("status")).toContainText("вошли недавно");
  await expect(thief.page.getByRole("button", { name: /Завершить/ })).toHaveCount(0);
  await screen(thief, "Устройства").getByRole("listitem").nth(1).getByRole("button").click();
  await expect(screen(thief, "Устройство").getByRole("status")).toContainText("вошли недавно");
  await expect(thief.page.getByRole("button", { name: /Завершить/ })).toHaveCount(0);
  await thief.page.keyboard.press("Escape");
  await screen(thief, "Устройства").getByRole("button", { name: "Назад" }).click();
  await thief.page.getByRole("button", { name: "Пароль" }).click();
  await expect(thief.page.getByRole("status")).toContainText("вошли недавно");
  await expect(thief.page.getByLabel("Старый пароль")).toHaveCount(0);

  await list.first().getByRole("button").click();
  const card = screen(anna, "Устройство");
  await expect(card).toContainText("Это устройство");
  await expect(card).toContainText("127.0.0.1");
  await expect(card.getByRole("button", { name: "Завершить" })).toHaveCount(0);
  await card.getByRole("button", { name: "Назад" }).click();
  await list.nth(1).getByRole("button").click();
  await expect(card).toContainText("Первый вход");
  await card.getByRole("button", { name: "Завершить" }).click();
  // Показывать больше нечего, поэтому открывается список
  await expect(card).toBeHidden();
  await expect(list).toHaveCount(1);
  await expect(thief.page.getByRole("button", { name: "Войти" })).toBeVisible();

  const [phone, laptop] = await Promise.all([anna.enterElsewhere(), anna.enterElsewhere()]);
  await expect(list).toHaveCount(3);
  await press(anna, "Завершить все другие");
  await expect(list).toHaveCount(1);
  for (const other of [phone, laptop]) {
    await expect(other.page.getByRole("button", { name: "Войти" })).toBeVisible();
  }
  await expect(list.first()).toContainText("В сети");
});

test("у устройства видно место, модель и VPN", async ({ browser }) => {
  const anna = await Person.register(browser, "Анна");
  const { page } = anna;
  await anna.enterElsewhere();
  // Сценарии идут с одного компьютера, а его адрес не говорит о месте
  await changeReplies(page, ClientWireOp.ListDevices, (reply) => {
    const [own, phone] = reply.devices;
    const known = { is_local: false, address: "203.0.113.24" };
    Object.assign(own, known, { city: "Новосибирск", country: "RU" });
    Object.assign(phone, known, {
      name: "Chrome 143, Android 16",
      model: "Pixel 9",
      country: "NL",
      is_vpn: true,
    });
    reply.place_source = "db-ip.com";
  });
  await anna.openSettings("Устройства");
  const list = screen(anna, "Устройства");
  await expect(list.getByText("Новосибирск, Россия")).toBeVisible();
  await expect(list.getByRole("link", { name: "db-ip.com" })).toBeVisible();

  await list.getByRole("button", { name: "Нидерланды, похоже на VPN" }).click();
  const card = screen(anna, "Устройство");
  const fact = (name: string) => card.getByRole("term").filter({ hasText: name }).locator("+ dd");
  await expect(fact("Модель")).toHaveText("Pixel 9");
  await expect(fact("Место")).toHaveText("Нидерланды");
  await expect(fact("Сеть")).toHaveText("Похоже на VPN");
  await expect(fact("IP-адрес")).toHaveText("203.0.113.24");
  await expect(fact("Первый вход")).toContainText("Сегодня в");
  await expect(card.getByRole("link", { name: "db-ip.com" })).toHaveAttribute(
    "href",
    "https://db-ip.com",
  );
  await page.keyboard.press("Escape");
  await expect(list.getByText("Другие устройства")).toBeVisible();
});

test("пароль меняется только со старым, а другие устройства выходят", async ({ browser }) => {
  const [anna, boris] = await Person.pair(browser);
  await anna.send("До смены");
  const laptop = await anna.enterElsewhere();
  await anna.openSettings("Пароль");
  const form = screen(anna, "Пароль");
  const old = form.getByLabel("Старый пароль");
  const next = form.getByLabel("Новый пароль");
  const submit = form.getByRole("button", { name: "Сменить пароль" });

  await old.fill(anna.password);
  await next.fill("password1");
  await expect(submit).toBeDisabled();
  await next.fill(anna.password);
  await submit.click();
  await expect(form.getByRole("alert")).toHaveText("Новый пароль совпадает со старым");
  await form.getByRole("button", { name: "Показать пароль" }).first().click();
  await expect(old).toHaveAttribute("type", "text");

  const replaced = newPassword();
  await old.fill(newPassword());
  await next.fill(replaced);
  await submit.click();
  await expect(form.getByRole("alert")).toHaveText("Старый пароль неверный");
  await old.fill(anna.password);
  await submit.click();
  await expect(form.getByRole("status")).toContainText("Пароль изменён");
  await expect(laptop.page.getByRole("button", { name: "Войти" })).toBeVisible();
  await anna.send("После смены");
  await expect(boris.page.getByText("После смены").first()).toBeVisible();

  await laptop.submitLogin();
  await expect(laptop.page.getByText("Неверный логин или пароль")).toBeVisible();
  await laptop.submitLogin(replaced);
  await laptop.expectSignedIn();
  await laptop.openChat(boris);
  await expect(laptop.message("До смены")).toBeVisible();
});

test("ответ о смене пароля потерялся: приложение само узнаёт, что пароль уже новый", async ({
  browser,
}) => {
  const anna = await Person.register(browser, "Анна");
  await anna.openSettings("Пароль");
  await loseReply(anna.page, ClientWireOp.FinishPasswordChange);
  await anna.page.getByLabel("Старый пароль").fill(anna.password);
  anna.password = newPassword();
  await anna.page.getByLabel("Новый пароль").fill(anna.password);
  await press(anna, "Сменить пароль");
  await expect(anna.page.getByText("Пароль изменён")).toBeVisible();
  await anna.enterElsewhere();
});

test("выход спрашивает согласие и стирает ключи с устройства", async ({ browser }) => {
  const anna = await Person.register(browser, "Анна");
  const { page } = anna;
  await anna.openSettings();
  const dialog = page.getByRole("dialog", { name: "Выйти из аккаунта?" });
  await press(anna, "Выйти");
  await page.keyboard.press("Escape");
  await expect(dialog).toBeHidden();
  await expect(screen(anna, "Настройки")).toBeVisible();

  await press(anna, "Выйти");
  await page.route("**/api/auth/logout", (route) => route.abort());
  await dialog.getByRole("button", { name: "Выйти" }).click();
  await expect(dialog.getByRole("alert")).toContainText("Нет связи с сервером");
  await page.unroute("**/api/auth/logout");
  await dialog.getByRole("button", { name: "Выйти" }).click();
  await expect(page.getByRole("button", { name: "Войти" })).toBeVisible();

  await page.goto("/");
  await expect(page.getByRole("button", { name: "Войти" })).toBeVisible();
  await anna.submitLogin();
  await anna.expectSignedIn();
});

import { expect, test } from "./support/test";
import { newPassword, Person } from "./support/person";

test("вход переживает перезагрузку страницы", async ({ browser }) => {
  const anna = await Person.register(browser, "Анна");
  await anna.page.reload();
  await anna.expectSignedIn();
});

test("с неверным паролем войти нельзя, с верным можно", async ({ browser }) => {
  const anna = await Person.register(browser, "Анна");
  await anna.switchToNewDevice();
  await anna.submitLogin(newPassword());
  await expect(anna.page.getByText(/неверн/i)).toBeVisible();
  await anna.submitLogin();
  await anna.expectSignedIn();
});

test("занятое имя пользователя второй раз не выдается", async ({ browser }) => {
  const anna = await Person.register(browser, "Анна");
  const other = await Person.open(browser, "Борис");
  await other.page.goto("/auth");
  await other.page.getByRole("button", { name: "Регистрация" }).click();
  await other.page.getByLabel("Имя пользователя").fill(anna.username);
  await expect(other.page.getByText(/занят/i)).toBeVisible();
  await expect(other.page.getByRole("button", { name: "Создать аккаунт" })).toBeDisabled();
});

test("ключ восстановления возвращает переписку, старый пароль больше не подходит", async ({
  browser,
}) => {
  const [anna, boris] = await Promise.all([
    Person.register(browser, "Анна"),
    Person.register(browser, "Борис"),
  ]);
  await anna.openChat(boris);
  await anna.send("Это должно вернуться");

  const oldPassword = anna.password;
  await anna.resetPassword();
  await anna.openChat(boris);
  await expect(anna.message("Это должно вернуться")).toBeVisible();

  await anna.switchToNewDevice();
  await anna.submitLogin(oldPassword);
  await expect(anna.page.getByText(/неверн/i)).toBeVisible();
});

test("собеседник сменил пароль при открытом чате: переписка продолжается сама", async ({ browser }) => {
  const [anna, boris] = await Person.pair(browser);
  await Person.greet(anna, boris);
  await boris.resetPassword();
  // Анна ничего не перезагружала, её приложение ещё помнит прежние ключи Бориса
  await anna.send("Ты тут?");
  await boris.openChat(anna);
  await expect(boris.message("Ты тут?")).toBeVisible();
  await expect(boris.message("И тебе привет")).toBeVisible();
  await boris.send("Да, сменил пароль");
  await expect(anna.message("Да, сменил пароль")).toBeVisible();
});

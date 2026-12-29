import { randomBytes } from "node:crypto";
import { expect, type Browser, type BrowserContext, type Page } from "@playwright/test";

const random = (bytes: number) => randomBytes(bytes).toString("hex");

/** Буквы и цифры чередуются: повторы и ряды вроде 123 приложение не принимает. */
export const newPassword = () =>
  `K!${Array.from(randomBytes(8), (byte) => "bdfghkmn"[byte % 8] + ((byte >> 3) % 10)).join("")}`;

/** Человек со своим браузером: у каждого отдельные ключи и отдельный вход. */
export class Person {
  readonly username: string;
  readonly displayName: string;
  password = newPassword();
  recoveryKey = "";

  private constructor(
    private readonly browser: Browser,
    public context: BrowserContext,
    public page: Page,
    name: string,
  ) {
    const id = random(4);
    this.username = `user_${id}`;
    this.displayName = `${name} ${id}`;
  }

  static async open(browser: Browser, name: string): Promise<Person> {
    const context = await browser.newContext();
    return new Person(browser, context, await context.newPage(), name);
  }

  static async register(browser: Browser, name: string): Promise<Person> {
    const person = await Person.open(browser, name);
    await person.signUp();
    return person;
  }

  /** Заполняет форму и останавливается на показе ключа восстановления. */
  async fillRegistration(): Promise<void> {
    const { page } = this;
    await page.goto("/auth");
    await page.getByRole("button", { name: "Регистрация" }).click();
    await page.getByLabel("Имя", { exact: true }).fill(this.displayName);
    await page.getByLabel("Почта").fill(`${this.username}@example.test`);
    await page.getByLabel("Имя пользователя").fill(this.username);
    await page.getByLabel("Пароль", { exact: true }).fill(this.password);
    await expect(page.getByText("Свободен")).toBeVisible();
    await page.getByRole("button", { name: "Создать аккаунт" }).click();
    this.recoveryKey = (await page.locator("code").innerText()).trim();
  }

  async signUp(): Promise<void> {
    await this.fillRegistration();
    await this.page.getByRole("button", { name: "Перейти в мессенджер" }).click();
    await this.expectSignedIn();
  }

  /** Включает светлую тему до открытия приложения. */
  async preferLight(): Promise<void> {
    await this.page.addInitScript(() => localStorage.setItem("cryptox_theme", "light"));
  }

  /** Двое с открытым у первого чатом. */
  static async pair(browser: Browser): Promise<[Person, Person]> {
    const people = await Promise.all([
      Person.register(browser, "Анна"),
      Person.register(browser, "Борис"),
    ]);
    await people[0].openChat(people[1]);
    return people;
  }

  /** Пока человеку не ответили, собеседник для него незнакомец и видит меньше. */
  static async greet(one: Person, other: Person): Promise<void> {
    await one.send("Привет");
    await other.openChat(one);
    await other.send("И тебе привет");
    await expect(one.message("И тебе привет")).toBeVisible();
  }

  async expectSignedIn(): Promise<void> {
    await expect(this.page.getByRole("textbox", { name: "Поиск" })).toBeVisible();
  }

  /** Другое устройство: чистый браузер без ключей и входа. */
  async switchToNewDevice(): Promise<void> {
    await this.context.close();
    this.context = await this.browser.newContext();
    this.page = await this.context.newPage();
    await this.page.goto("/auth");
  }

  /** Второе устройство того же человека. Первое остаётся открытым. */
  async enterElsewhere(): Promise<Person> {
    const other = await Person.open(this.browser, "");
    const { username, displayName, password } = this;
    Object.assign(other, { username, displayName, password });
    await other.page.goto("/auth");
    await other.submitLogin();
    await other.expectSignedIn();
    return other;
  }

  /** Открывает раздел настроек через меню. */
  async openSettings(section?: string): Promise<void> {
    await this.page.getByRole("button", { name: "Меню" }).click();
    await this.page.getByRole("button", { name: "Настройки" }).click();
    if (section) await this.page.getByRole("button", { name: section }).click();
  }

  async submitLogin(password = this.password): Promise<void> {
    await this.page.getByLabel("Логин или почта").fill(this.username);
    await this.page.getByLabel("Пароль", { exact: true }).fill(password);
    await this.page.getByRole("button", { name: "Войти" }).click();
  }

  /** Меняет пароль ключом восстановления на новом устройстве. */
  async resetPassword(): Promise<void> {
    await this.switchToNewDevice();
    const { page } = this;
    this.password = newPassword();
    await page.getByRole("button", { name: "Забыли пароль?" }).click();
    await page.getByLabel("Логин или почта").fill(this.username);
    await page.getByLabel(/Резервный ключ/).fill(this.recoveryKey);
    await page.getByLabel("Новый пароль").fill(this.password);
    await page.getByRole("button", { name: "Обновить пароль" }).click();
    await this.expectSignedIn();
  }

  async openChat(peer: Person): Promise<void> {
    await this.page.getByRole("textbox", { name: "Поиск" }).fill(peer.username);
    // В открытом чате то же имя есть на аватаре в ленте
    await this.page.locator("aside").getByRole("button", { name: peer.displayName }).click();
    await expect(this.messageInput).toBeVisible();
  }

  get messageInput() {
    return this.page.getByRole("textbox", { name: "Сообщение", exact: true });
  }

  /** Сообщение в ленте, а не его начало в списке чатов. */
  message(text: string) {
    return this.page.locator("[data-msg-short]").filter({ hasText: text });
  }

  async send(text: string): Promise<void> {
    await this.messageInput.fill(text);
    await this.page.getByRole("button", { name: "Отправить сообщение" }).click();
    await expect(this.message(text)).toBeVisible();
  }

  /** Пишет подряд, не дожидаясь каждого сообщения, а в конце ждёт последнее. */
  async sendMany(count: number, text: (index: number) => string): Promise<void> {
    for (let index = 0; index < count; index += 1) {
      await this.messageInput.fill(text(index));
      await this.messageInput.press("Enter");
    }
    const last = this.message(text(count - 1));
    await expect(last.getByTitle(/Отправлено|Прочитано/)).toBeVisible();
  }

  async openMessageMenu(text: string, item: string): Promise<void> {
    await this.message(text).getByText(text).click({ button: "right" });
    await this.page.getByRole("button", { name: item, exact: true }).click();
  }

  /** Меню с такой же кнопкой ещё исчезает, поэтому кнопка ищется внутри окна. */
  async confirmDelete(): Promise<void> {
    const window = this.page.getByRole("dialog", { name: "Удалить сообщение?" });
    await window.getByRole("button", { name: "Удалить" }).click();
  }
}

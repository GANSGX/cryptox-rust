import { expect, test } from "./support/test";
import { ClientWireOp } from "../src/lib/proto/wireTypes";
import { holdRequest } from "./support/network";
import { Person } from "./support/person";

let anna: Person;
let boris: Person;

test.beforeEach(async ({ browser }) => {
  [anna, boris] = await Person.pair(browser);
});

const row = (person: Person, name: string) =>
  person.page.locator("aside").getByRole("button", { name });

/** Имена чатов сверху вниз. */
const order = (person: Person, names: string[]) => async () => {
  const rows = await person.page.locator("aside button").allInnerTexts();
  return rows.map((text) => names.find((name) => text.includes(name))).filter(Boolean);
};

async function togglePin(person: Person, name: string, item: "Закрепить" | "Открепить") {
  await row(person, name).click({ button: "right" });
  await person.page.getByRole("button", { name: item, exact: true }).click();
}

test("Избранное есть сразу, а записи видны только хозяину и на всех устройствах", async () => {
  const { page } = anna;
  await row(anna, "Избранное").click();
  await expect(page.getByText(/был\(а\) недавно|в сети/)).toHaveCount(0);
  await anna.send("Купить хлеб");
  await anna.send("Позвонить маме");
  await expect(row(anna, "Избранное")).toContainText("Позвонить маме");
  await expect(page.getByText("печатает...")).toHaveCount(0);

  await anna.openMessageMenu("Купить хлеб", "Удалить");
  const dialog = page.getByRole("dialog", { name: "Удалить сообщение?" });
  await expect(dialog.getByText("Удалить и у собеседника")).toHaveCount(0);
  await anna.confirmDelete();
  await expect(anna.message("Купить хлеб")).toHaveCount(0);

  await anna.switchToNewDevice();
  await anna.submitLogin();
  await anna.expectSignedIn();
  await anna.page.getByRole("textbox", { name: "Поиск" }).fill("избр");
  await row(anna, "Избранное").click();
  await expect(anna.message("Позвонить маме")).toBeVisible();
  await expect(anna.message("Купить хлеб")).toHaveCount(0);
  await expect(row(boris, "Избранное")).not.toContainText("Позвонить");
});

test("закреплённый чат остаётся наверху на всех устройствах", async ({ browser }) => {
  const vera = await Person.register(browser, "Вера");
  await anna.send("Привет, Борис");
  await anna.openChat(vera);
  await anna.send("Привет, Вера");
  const names = [vera.displayName, boris.displayName, "Избранное"];
  const [first, second, saved] = names;
  await expect.poll(order(anna, names)).toEqual([first, second, saved]);

  // Второе окно того же человека узнаёт о закреплении само
  const other = await anna.context.newPage();
  // Первый запрос задержался в пути: сессия всё равно открывается одна
  const release = await holdRequest(other, ClientWireOp.GetState);
  setTimeout(release, 1_500);
  await other.goto("/");
  const window2 = { page: other } as Person;
  await expect.poll(order(window2, names)).toEqual([first, second, saved]);

  await togglePin(anna, boris.displayName, "Закрепить");
  await togglePin(anna, "Избранное", "Закрепить");
  for (const window of [anna, window2]) {
    await expect.poll(order(window, names)).toEqual([saved, second, first]);
  }
  await anna.send("Ещё одно Вере");
  await expect(row(anna, vera.displayName)).toContainText("Ещё одно Вере");
  await expect.poll(order(anna, names)).toEqual([saved, second, first]);
  await expect(row(anna, "Избранное").getByTitle("Закреплён")).toBeVisible();

  await togglePin(window2, "Избранное", "Открепить");
  await expect.poll(order(anna, names)).toEqual([second, first, saved]);
  await anna.switchToNewDevice();
  await anna.submitLogin();
  await expect.poll(order(anna, names)).toEqual([second, first, saved]);
});

test("меню чата закрывается и не появляется там, где закреплять нечего", async () => {
  const { page } = anna;
  const pin = page.getByRole("button", { name: "Закрепить", exact: true });
  await row(anna, "Избранное").click({ button: "right" });
  await expect(pin).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(pin).toHaveCount(0);
  await expect(anna.messageInput).toBeVisible();
  // С Борисом ещё не переписывались
  await row(anna, boris.displayName).click({ button: "right" });
  await expect(pin).toHaveCount(0);
});

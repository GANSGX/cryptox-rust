import { expect, test } from "./support/test";
import { Person } from "./support/person";

let anna: Person;
let boris: Person;

test.beforeEach(async ({ browser }) => {
  [anna, boris] = await Person.pair(browser);
});

const button = (name: string) => anna.page.getByRole("button", { name, exact: true });
const input = () => anna.page.getByRole("textbox", { name: "Поиск по сообщениям" });
const result = (text: string) => anna.page.getByRole("button", { name: new RegExp(text) });

test("сообщение находится даже в начале длинной переписки", async () => {
  test.slow();
  await anna.send("Ключ от дачи под камнем");
  await anna.sendMany(105, (index) => `Обычное сообщение ${index}`);
  await anna.page.reload();
  await anna.openChat(boris);
  // Старое ещё не загружено
  await expect(anna.message("Обычное сообщение 104")).toBeVisible();
  await expect(anna.message("Ключ от дачи")).toHaveCount(0);

  await button("Поиск в чате").click();
  await input().fill("ДАЧИ");
  await result("Ключ от дачи").click();
  await expect(anna.message("Ключ от дачи под камнем")).toBeInViewport();

  await anna.page.getByRole("button", { name: "Прокрутить вниз" }).click();
  await expect(anna.message("Обычное сообщение 104")).toBeInViewport();

  // Совпадений больше страницы: остальные догружаются прокруткой
  await input().fill("обычное");
  const found = anna.page.getByRole("button", { name: /Обычное сообщение/ });
  // Двадцать результатов и строка в списке чатов
  await expect(found).toHaveCount(21);
  await found.last().scrollIntoViewIfNeeded();
  await expect.poll(() => found.count()).toBeGreaterThan(21);
});

test("по совпадениям можно ходить кнопками и с клавиатуры", async () => {
  for (const text of ["чай первый", "кофе", "чай второй", "чай третий"]) await anna.send(text);
  await button("Поиск в чате").click();
  await input().fill("чай");
  await expect(result("чай первый")).toBeVisible();
  await expect(result("кофе")).toHaveCount(0);
  await input().press("Enter");
  await expect(anna.message("чай второй")).toBeInViewport();
  await input().press("Shift+Enter");
  await button("Предыдущее совпадение").click();
  await button("Следующее совпадение").click();
  await button("Следующее совпадение").click();

  await input().fill("какао");
  await expect(anna.page.getByText("Совпадений не найдено")).toBeVisible();
  await button("Очистить или закрыть поиск").click();
  await expect(input()).toHaveValue("");
  await button("Очистить или закрыть поиск").click();
  await expect(input()).toHaveCount(0);
});

test("календарь показывает день и период", async () => {
  await anna.send("сегодняшнее");
  const today = String(new Date().getDate());
  // Прежний месяц ещё исчезает, поэтому нужен последний
  const day = (text: string) => anna.page.getByRole("button", { name: text, exact: true }).last();
  const open = () => button("Поиск по дате или периоду").click();

  await button("Поиск в чате").click();
  await open();
  await day(today).click();
  await button("Перейти к дате").click();
  await expect(anna.message("сегодняшнее")).toBeInViewport();
  await button("Убрать дату").click();

  await open();
  await button("Период").click();
  await button("Предыдущий месяц").click();
  await button("Предыдущий месяц").click();
  await day("20").click();
  await day("10").click();
  await button("Показать за период").click();
  await expect(anna.page.getByText("Совпадений не найдено")).toBeVisible();
  await button("Убрать дату").click();

  await open();
  await button("День").click();
  await day("15").click();
  await button("Перейти к дате").click();
  await expect(anna.page.getByText("Совпадений не найдено")).toBeVisible();

  // Начало периода давно, конец сегодня
  await open();
  await button("Период").click();
  await day("1").click();
  await button("Следующий месяц").click();
  await button("Следующий месяц").click();
  await day(today).click();
  await button("Показать за период").click();
  await expect(result("сегодняшнее")).toHaveCount(2);

  await open();
  await button("Закрыть календарь").click();
  await expect(button("Показать за период")).toHaveCount(0);
});

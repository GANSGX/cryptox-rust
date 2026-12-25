import type { Browser, Page } from "@playwright/test";
import { expect, test } from "./support/test";
import { serveWatch, troubled } from "./support/watchData";

const statusPage = process.env.CRYPTOX_STATUS_PAGE ?? "";
const dashboardPage = process.env.CRYPTOX_DASHBOARD_PAGE ?? "";

const open = async (browser: Browser, colorScheme: "light" | "dark" = "dark") =>
  (await browser.newContext({ colorScheme, viewport: { width: 1200, height: 900 } })).newPage();

const card = (page: Page, name: string) => page.getByRole("region", { name, exact: true });
const details = (page: Page) => page.getByRole("dialog");

test("настоящее наблюдение видит работающий сервер", async ({ browser }) => {
  const status = await open(browser);
  await status.goto(statusPage);
  await expect(status.getByRole("heading", { name: "Всё работает" })).toBeVisible({ timeout: 30_000 });
  await expect(status.getByRole("article")).toHaveCount(4);
  await expect(status.getByText("Не было ни одного.")).toBeVisible();

  const dashboard = await open(browser);
  await dashboard.goto(dashboardPage);
  await expect(card(dashboard, "Сервисы").getByText("работает", { exact: true })).toHaveCount(4);
  // Хранилища не подключены: вместо пустоты сказано, что сделать
  await expect(card(dashboard, "Журнал").getByText(/Запустите just observe/)).toBeVisible();
  await expect(card(dashboard, "Автотесты").getByText(/just check/)).toBeVisible();
});

test("публичный статус показывает сбой, его историю и день, когда он был", async ({ browser }) => {
  const page = await open(browser, "light");
  await serveWatch(page, troubled());
  await page.goto(statusPage);
  await expect(page.getByRole("heading", { name: "Есть сбой" })).toBeVisible();
  await expect(page.getByText("продолжается")).toBeVisible();
  await expect(page.getByText("длился 2 ч 10 мин")).toBeVisible();
  await expect(page.getByText("работало 99,99% времени")).toBeVisible();

  const bars = page.getByRole("slider", { name: "Фото, видео и файлы, 90 дней" });
  await bars.press("ArrowLeft");
  await expect(bars).toHaveAttribute("aria-valuetext", /не работало 1 ч 5 мин, с перебоями 1 ч 15 мин/);
  await bars.press("ArrowRight");
  await expect(page.getByText("сбоев не было")).toBeVisible();
  await bars.press("Tab");
  await expect(page.getByText("сбоев не было")).toBeHidden();
  const box = await bars.boundingBox();
  if (!box) throw new Error("полосок не видно");
  await page.mouse.move(box.x + 3, box.y + 10);
  await expect(page.getByText("нет данных", { exact: true })).toBeVisible();
  await page.mouse.move(0, 0);
  await expect(page.getByText("нет данных", { exact: true })).toBeHidden();
});

test("без свежих проверок статус не говорит, что всё работает", async ({ browser }) => {
  const page = await open(browser);
  const data = troubled();
  data.status.services.forEach((service) => (service.state = "works"));
  data.status.is_fresh = false;
  await serveWatch(page, data);
  await page.goto(statusPage);
  await expect(page.getByRole("heading", { name: "Нет свежих данных" })).toBeVisible();
  await expect(page.getByText("работает", { exact: true })).toHaveCount(0);

  await page.unroute(/\/api\//);
  await page.route(/\/api\//, (route) => route.abort());
  await page.reload();
  await expect(page.getByText("Страница статуса не отвечает")).toBeVisible();
});

test("дашборд объясняет беду и доводит до места в коде", async ({ browser }) => {
  const page = await open(browser);
  const asked = await serveWatch(page, troubled());
  await page.goto(dashboardPage);
  await expect(page.getByRole("heading", { name: "Нужна помощь" })).toBeVisible();
  await expect(page.getByText("без остановок 6 д 4 ч")).toBeVisible();

  await page.getByRole("button", { name: /сбоев 4 из 4/ }).click();
  await expect(details(page).getByText("Проверьте свободное место.")).toBeVisible();
  await details(page).getByRole("button", { name: "Закрыть" }).click();
  await expect(details(page)).toBeHidden();

  await card(page, "Ошибки").getByRole("button", { name: /ошибка записи на диск.*новая, 4 раза/ }).click();
  await expect(details(page).getByText(/history_store\.rs:13/)).toBeVisible();
  await expect(details(page).getByText("Итог: сервер не справился.")).toBeVisible();
  await expect(details(page).getByRole("listitem").filter({ hasText: "Запись на диск" })).toContainText("1,2 с");
  await page.keyboard.press("Escape");
  await expect(details(page)).toBeHidden();

  await card(page, "Сервисы").getByRole("button", { name: /Фото, видео и файлы/ }).click();
  await expect(details(page).getByText("не работает")).toBeVisible();
  await details(page).getByRole("button", { name: /Загрузить файл/ }).click();
  await expect(details(page).getByRole("heading", { name: "Загрузить файл" })).toBeVisible();
  await expect(details(page).getByText(/занял 1,24 с/)).toBeVisible();
  await page.keyboard.press("Escape");

  await card(page, "Сервисы").getByRole("button", { name: /Приложение/ }).click();
  await expect(details(page).getByText(/делать ничего не нужно/)).toBeVisible();
  await page.keyboard.press("Escape");
  await card(page, "Самые долгие запросы").getByRole("button", { name: /Отправить сообщение/ }).click();
  await expect(details(page).getByText(/занял 12 мс/)).toBeVisible();
  expect(asked.at(-1)?.pathname).toBe("/api/trace/cd34");
});

test("журнал ищет, отбирает ошибки и открывает запись", async ({ browser }) => {
  const page = await open(browser, "light");
  const asked = await serveWatch(page, troubled());
  await page.goto(dashboardPage);
  const journal = card(page, "Журнал");
  await expect(journal.getByRole("listitem")).toHaveCount(100);
  await journal.getByRole("button", { name: "Показать все 130" }).click();
  await expect(journal.getByRole("listitem")).toHaveCount(130);
  await journal.getByRole("searchbox").fill("событие 12");
  await expect(journal.getByRole("listitem")).toHaveCount(11);
  await journal.getByRole("searchbox").fill("нет такого");
  await expect(journal.getByText("Записей нет.")).toBeVisible();
  await journal.getByRole("searchbox").fill("");
  await journal.getByRole("button", { name: "только ошибки" }).click();
  await page.getByRole("group", { name: "Период" }).getByRole("button", { name: "неделя" }).click();
  const wanted = (url: URL) => url.searchParams.get("level") === "errors" && url.searchParams.get("hours") === "168";
  await expect.poll(() => asked.some((url) => url.pathname === "/api/journal" && wanted(url))).toBe(true);
  await journal.getByRole("button", { name: /ошибка записи на диск: нет места/ }).click();
  await expect(details(page).getByText("src/state/history_store.rs:13")).toBeVisible();
  await expect(details(page).getByText("Путь запроса")).toBeVisible();
});

test("график показывает точное значение мышью и стрелками", async ({ browser }) => {
  const page = await open(browser);
  await serveWatch(page, troubled());
  await page.goto(dashboardPage);
  const chart = page.getByRole("slider", { name: "Скорость ответа" });
  const box = await chart.boundingBox();
  if (!box) throw new Error("графика не видно");
  await page.mouse.move(box.x + (box.width * 100) / 240, box.y + 20);
  await expect(chart.getByText(/: 63 мс$/)).toBeVisible();
  await page.mouse.move(box.x + (box.width * 155) / 240, box.y + 20);
  await expect(chart.getByText(/нет данных/)).toBeVisible();
  await page.mouse.move(0, 0);
  await chart.press("ArrowLeft");
  await expect(chart).toHaveAttribute("aria-valuenow", "239");
  await page.getByRole("button", { name: /Запросов с ошибкой/ }).click();
  await expect(page.getByRole("slider", { name: "Запросов с ошибкой" })).toBeVisible();
  await page.getByRole("button", { name: "Что такое «Запросов с ошибкой»" }).click();
  await expect(page.getByText(/Неверный пароль сюда не входит/)).toBeVisible();
});

test("молчание наблюдения на дашборде видно", async ({ browser }) => {
  const page = await open(browser);
  const data = troubled();
  data.overview.latest.problems = data.overview.latest.problems.slice(1);
  data.overview.latest.numbers.latency_ms = null;
  data.points.forEach((point) => (point[1] = null));
  await serveWatch(page, data);
  await page.goto(dashboardPage);
  await expect(page.getByRole("heading", { name: "Есть на что посмотреть" })).toBeVisible();
  await expect(card(page, "Скорость ответа").getByText("За это время измерений нет.")).toBeVisible();
  await expect(page.getByText("пока не было")).toBeVisible();
  await page.unroute(/\/api\//);
  await page.route(/\/api\//, (route) => route.abort());
  await expect(page.getByRole("heading", { name: "Нет свежих проверок" })).toBeVisible();
  // Последние данные остаются на экране, но рядом сказано, что связи нет
  await expect(card(page, "Самые долгие запросы").getByText("Отправить сообщение")).toBeVisible();
  await page.reload();
  await expect(page.getByText("Нет связи с наблюдением")).toBeVisible();
});

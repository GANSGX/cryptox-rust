import { expect, test } from "./support/test";
import { ClientWireOp } from "../src/lib/proto/wireTypes";
import type { Page } from "@playwright/test";
import { forgeKeyLog, loseReply } from "./support/network";
import { newPassword, Person } from "./support/person";

test("формы объясняют, что именно не так", async ({ page }) => {
  await page.goto("/auth");
  const press = (name: string) => page.getByRole("button", { name, exact: true }).click();
  const says = (text: string | RegExp) => expect(page.getByText(text).first()).toBeVisible();

  await press("Войти");
  await says("Укажите username или mail");
  await page.getByLabel("Логин или почта").fill("nobody_here");
  await press("Войти");
  await says("Укажите password");

  await press("Регистрация");
  await press("Создать аккаунт");
  await says("Укажите имя");
  await page.getByLabel("Имя", { exact: true }).fill("Анна");
  await page.getByLabel("Почта").fill("anna@example");
  await press("Создать аккаунт");
  await says("Укажите корректный mail");
  await page.getByLabel("Почта").fill("anna@example.test");
  await page.getByLabel("Имя пользователя").fill("ab");
  await says("Минимум 3 символа");
  await press("Создать аккаунт");
  await says("Username должен содержать минимум 3 символа");
  await page.getByLabel("Имя пользователя").fill("анна");
  await says("Латиница, цифры, _");
  await page.getByLabel("Имя пользователя").fill("free_name_1");
  await says("Свободен");
  for (const weak of ["short", "пароль123", "Password123!"]) {
    await page.getByLabel("Пароль", { exact: true }).fill(weak);
    await press("Создать аккаунт");
    await says(/^Пароль/);
  }
  await page.getByRole("button", { name: "Показать или скрыть пароль" }).click();
  await expect(page.getByLabel("Пароль", { exact: true })).toHaveAttribute("type", "text");
});

test("тема переключается и запоминается", async ({ page }) => {
  await page.goto("/auth");
  const root = page.locator("html");
  await expect(root).toHaveAttribute("data-theme", "dark");
  const toggle = page.getByRole("button", { name: "Переключить тему оформления" });
  await toggle.click();
  await expect(root).toHaveAttribute("data-theme", "light");
  await page.reload();
  await expect(root).toHaveAttribute("data-theme", "light");
  await page.evaluate(() => Object.assign(document, { startViewTransition: undefined }));
  await toggle.click();
  await expect(root).toHaveAttribute("data-theme", "dark");
});

/** Светлый текст на светлом фоне: так выглядит забытая в коде вторая тема. */
const paleText = (page: Page) =>
  page.evaluate(() =>
    [...document.querySelectorAll<HTMLElement>("h1, h2, h3, p, span, label, input, button")]
      .filter((el) => el.offsetParent && [...el.childNodes].some((n) => n.nodeType === 3 && n.textContent?.trim()))
      .filter((el) => {
        const canvas = document.createElement("canvas").getContext("2d", { willReadFrequently: true })!;
        const lightness = (color: string) => {
          canvas.clearRect(0, 0, 1, 1);
          canvas.fillStyle = color;
          canvas.fillRect(0, 0, 1, 1);
          const [r, g, b, a] = canvas.getImageData(0, 0, 1, 1).data;
          return a < 128 ? undefined : (r + g + b) / 765;
        };
        let behind: number | undefined;
        for (let at: HTMLElement | null = el; at && behind === undefined; at = at.parentElement) {
          if (getComputedStyle(at).backgroundImage !== "none") return false;
          behind = lightness(getComputedStyle(at).backgroundColor);
        }
        const text = lightness(getComputedStyle(el).color) ?? 1;
        return Math.abs(text - (behind ?? 1)) < 0.2;
      })
      .map((el) => el.textContent),
  );

test("светлая тема читается при регистрации, восстановлении и в переписке", async ({ browser }) => {
  const [anna, boris] = await Promise.all([Person.open(browser, "Анна"), Person.register(browser, "Борис")]);
  await anna.preferLight();
  await anna.page.goto("/auth");
  await anna.page.getByRole("button", { name: "Забыли пароль?" }).click();
  await expect(anna.page.getByLabel("Новый пароль")).toBeVisible();
  expect(await paleText(anna.page)).toEqual([]);
  await anna.fillRegistration();
  expect(await paleText(anna.page)).toEqual([]);
  await anna.page.getByRole("button", { name: "Перейти в мессенджер" }).click();
  await anna.openChat(boris);
  await anna.send("При свете");
  await expect(anna.page.locator("html")).toHaveAttribute("data-theme", "light");
  expect(await paleText(anna.page)).toEqual([]);
  await anna.page.getByRole("button", { name: /При свете/ }).click();
  await expect(anna.message("При свете")).toBeVisible();
});

test("закрытый сервером сеанс стирает ключи с устройства", async ({ browser }) => {
  const [anna] = await Person.pair(browser);
  await anna.send("Секрет");
  const { page } = anna;
  await page.evaluate(() => fetch("/api/auth/logout", { method: "POST" }));
  await expect(page.getByLabel("Логин или почта")).toBeVisible();
  const kept = await page.evaluate(async () => {
    const databases = await indexedDB.databases();
    const counts = databases.map(
      ({ name }) =>
        new Promise<number>((resolve) => {
          const opening = indexedDB.open(name!);
          opening.onsuccess = () => {
            const db = opening.result;
            const stores = [...db.objectStoreNames];
            if (stores.length === 0) return resolve(0);
            const tx = db.transaction(stores);
            const sizes = stores.map((store) => tx.objectStore(store).count());
            tx.oncomplete = () => resolve(sizes.reduce((sum, size) => sum + size.result, 0));
          };
        }),
    );
    return (await Promise.all(counts)).reduce((sum, count) => sum + count, 0);
  });
  expect(kept).toBe(0);
});

test("сервер подделал журнал ключей: писать нельзя, пока обман не прекратится", async ({ browser }) => {
  const [anna, boris] = await Person.pair(browser);
  await anna.send("Пока всё честно");
  const { page } = anna;
  const repair = await forgeKeyLog(page);
  await page.reload();
  await anna.expectSignedIn();
  const chat = page.getByRole("button", { name: boris.displayName });
  await chat.click();
  await expect(page.getByRole("alert").filter({ hasText: "Чат заблокирован" })).toContainText(boris.displayName);
  await expect(anna.messageInput).toHaveCount(0);

  // Обман не запоминается как правда: честный журнал снова открывает чат
  await repair();
  await page.reload();
  await chat.click();
  await expect(anna.message("Пока всё честно")).toBeVisible();
  await anna.send("Снова можно");
  await boris.openChat(anna);
  await expect(boris.message("Снова можно")).toBeVisible();
});

test("приложение само дожидается сервера", async ({ browser }) => {
  const [anna] = await Person.pair(browser);
  const { page } = anna;
  await page.route("**/rpc/v1/client-wire", (route) => route.abort());
  await page.reload();
  await expect(page.getByText("Нет связи с сервером, подключаемся...")).toBeVisible();
  await page.unroute("**/rpc/v1/client-wire");
  await anna.expectSignedIn();
});

test("ключ восстановления проверяется до смены пароля", async ({ browser }) => {
  const anna = await Person.register(browser, "Анна");
  await anna.switchToNewDevice();
  const { page } = anna;
  await page.getByRole("button", { name: /Забыли пароль|Восстанов/ }).first().click();
  const submit = () => page.locator("form button[type=submit]").click();
  await submit();
  await expect(page.getByText("Заполните все поля")).toBeVisible();
  await page.getByPlaceholder("username / mail").fill(anna.username);
  await page.getByPlaceholder("CX-XXXX-XXXX-XXXX-XXXX").fill("CX-AAAA-BBBB-CCCC-DDDD");
  await page.getByPlaceholder("password").fill("слабый");
  await submit();
  await expect(page.getByText(/^Пароль:/)).toBeVisible();
  await page.getByPlaceholder("password").fill(newPassword());
  await submit();
  await expect(page.getByText(/неверн|не подош|не найден/i).first()).toBeVisible();
  // Прежний пароль по-прежнему действует
  await page.goto("/auth");
  await anna.submitLogin();
  await anna.expectSignedIn();
});

test("ответ потерялся по дороге, а аккаунт и новый пароль всё равно работают", async ({ browser }) => {
  const anna = await Person.open(browser, "Анна");
  await loseReply(anna.page, ClientWireOp.FinishRegister);
  await anna.signUp();
  await anna.switchToNewDevice();
  await anna.submitLogin();
  await anna.expectSignedIn();

  await anna.switchToNewDevice();
  const { page } = anna;
  await loseReply(page, ClientWireOp.FinishPasswordReset);
  await page.getByRole("button", { name: /Забыли пароль|Восстанов/ }).first().click();
  anna.password = newPassword();
  await page.getByPlaceholder("username / mail").fill(anna.username);
  await page.getByPlaceholder("CX-XXXX-XXXX-XXXX-XXXX").fill(anna.recoveryKey);
  await page.getByPlaceholder("password").fill(anna.password);
  await page.locator("form button[type=submit]").click();
  await anna.expectSignedIn();
});

test("без ключей на устройстве или с испорченными нужен вход по паролю", async ({ browser }) => {
  const anna = await Person.register(browser, "Анна");
  // Пустая страница того же сайта: пока приложение открыто, оно сохранит ключи заново
  await anna.page.route("**/blank", (route) =>
    route.fulfill({ contentType: "text/html", body: "<html></html>" }),
  );
  for (const damage of ["erase", "corrupt"]) {
    await anna.page.goto("/blank");
    await anna.page.evaluate(async (kind) => {
      const [{ name }] = await indexedDB.databases();
      await new Promise((resolve, reject) => {
        const opening = indexedDB.open(name!);
        opening.onerror = reject;
        opening.onsuccess = () => {
          const db = opening.result;
          const tx = db.transaction([...db.objectStoreNames], "readwrite");
          const store = tx.objectStore(db.objectStoreNames[0]);
          if (kind === "erase") store.clear();
          else {
            const keys = store.getAllKeys();
            const records = store.getAll();
            records.onsuccess = () => {
              const [record] = records.result;
              new Uint8Array(record.sealed)[0] ^= 1;
              store.put(record, keys.result[0]);
            };
          }
          tx.oncomplete = () => resolve(db.close());
        };
      });
    }, damage);
    await anna.page.goto("/");
    await anna.submitLogin();
    await anna.expectSignedIn();
  }
});

test("без модуля шифрования приложение не притворяется рабочим", async ({ browser }) => {
  const anna = await Person.register(browser, "Анна");
  await anna.switchToNewDevice();
  await anna.page.route("**/e2ee.wasm", (route) => route.abort());
  await anna.submitLogin();
  await expect(anna.page.getByText(/Модуль шифрования не загрузился/)).toBeVisible();
  await anna.page.unroute("**/e2ee.wasm");
  await anna.submitLogin();
  await anna.expectSignedIn();
});

test("ключ восстановления копируется кнопкой", async ({ browser }) => {
  const anna = await Person.open(browser, "Анна");
  await anna.context.grantPermissions(["clipboard-read", "clipboard-write"]);
  await anna.fillRegistration();
  const { page } = anna;
  const key = (await page.locator("code").innerText()).trim();
  await page.getByRole("button", { name: "Скопировать ключ" }).click();
  await expect.poll(() => page.evaluate(() => navigator.clipboard.readText())).toBe(key);
});

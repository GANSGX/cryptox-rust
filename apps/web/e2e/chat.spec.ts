import { expect, test } from "./support/test";
import { Person } from "./support/person";

let anna: Person;
let boris: Person;

test.beforeEach(async ({ browser }) => {
  [anna, boris] = await Person.pair(browser);
});

test("двое переписываются без перезагрузки страницы", async () => {
  await anna.send("Привет, Борис");
  await boris.openChat(anna);
  await expect(boris.message("Привет, Борис")).toBeVisible();
  await boris.send("Привет, Анна");
  await expect(anna.message("Привет, Анна")).toBeVisible();
});

test("правка и удаление видны собеседнику", async () => {
  await boris.openChat(anna);
  await anna.send("Встреча в пять");
  await expect(boris.message("Встреча в пять")).toBeVisible();

  await anna.openMessageMenu("Встреча в пять", "Изменить");
  await anna.send("Встреча в шесть");
  await expect(boris.message("Встреча в шесть")).toBeVisible();
  await expect(boris.message("Встреча в пять")).toHaveCount(0);

  await anna.openMessageMenu("Встреча в шесть", "Удалить");
  await anna.page.getByRole("checkbox", { name: /Также удалить для/ }).check();
  await anna.confirmDelete();
  await expect(anna.message("Встреча в шесть")).toHaveCount(0);
  await expect(boris.message("Встреча в шесть")).toHaveCount(0);
});

test("переписка открывается на новом устройстве", async () => {
  await anna.send("Видно везде");
  await anna.switchToNewDevice();
  await anna.submitLogin();
  await anna.expectSignedIn();
  await anna.openChat(boris);
  await expect(anna.message("Видно везде")).toBeVisible();
});

test("документ доходит без изменений", async () => {
  const content = "Договор\n".repeat(500);
  await anna.page.getByRole("button", { name: "Прикрепить файл" }).click();
  const chooser = anna.page.waitForEvent("filechooser");
  await anna.page.getByRole("menuitem", { name: "Документ" }).click();
  await (await chooser).setFiles({
    name: "dogovor.txt",
    mimeType: "text/plain",
    buffer: Buffer.from(content),
  });
  await anna.page.getByRole("button", { name: "Отправить", exact: true }).click();

  await boris.openChat(anna);
  const download = boris.page.waitForEvent("download");
  await boris.page.getByRole("button", { name: "Скачать файл dogovor.txt" }).click();
  const chunks: Buffer[] = [];
  for await (const chunk of await (await download).createReadStream()) chunks.push(chunk);
  expect(Buffer.concat(chunks).toString()).toBe(content);
});

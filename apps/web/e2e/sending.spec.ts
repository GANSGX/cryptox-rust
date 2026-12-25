import { ClientWireOp } from "../src/lib/proto/wireTypes";
import { confirmSending, pickFiles } from "./support/files";
import { holdRequest } from "./support/network";
import { Person } from "./support/person";
import { expect, test } from "./support/test";

let anna: Person;
let boris: Person;

test.beforeEach(async ({ browser }) => {
  [anna, boris] = await Person.pair(browser);
});

/** Борис видит чат уже после всего, что сделала Анна. */
async function borisSeesOnly(text: string, hidden: string): Promise<void> {
  await anna.send(text);
  await boris.openChat(anna);
  await expect(boris.message(text)).toBeVisible();
  await expect(boris.message(hidden)).toHaveCount(0);
  await expect(anna.message(hidden)).toHaveCount(0);
}

test("меню, открытое до ответа сервера, узнаёт об отправке", async () => {
  const release = await holdRequest(anna.page, ClientWireOp.SendChatMessage);
  await anna.send("Опичатка");
  await anna.message("Опичатка").getByText("Опичатка").click({ button: "right" });
  const edit = anna.page.getByRole("button", { name: "Изменить", exact: true });
  await expect(anna.page.getByRole("button", { name: "Ответить", exact: true })).toBeVisible();
  await expect(edit).toHaveCount(0);
  release();
  await edit.click();
  await anna.messageInput.fill("Опечатка");
  await anna.messageInput.press("Enter");
  await borisSeesOnly("Конец", "Опичатка");
  await expect(boris.message("Опечатка")).toBeVisible();
});

test("удалённое до ответа сервера не остаётся у собеседника", async () => {
  const release = await holdRequest(anna.page, ClientWireOp.SendChatMessage);
  await anna.send("Не туда");
  await anna.openMessageMenu("Не туда", "Удалить");
  await anna.confirmDelete();
  await expect(anna.message("Не туда")).toHaveCount(0);
  const removed = anna.page.waitForResponse(
    (response) => response.request().postDataBuffer()?.[1] === ClientWireOp.DeleteChatMessage,
  );
  release();
  await removed;
  await borisSeesOnly("Конец", "Не туда");
});

test("окно удаления, открытое до ответа сервера, удаляет настоящее сообщение", async () => {
  const release = await holdRequest(anna.page, ClientWireOp.SendChatMessage);
  await anna.send("Лишнее");
  await anna.openMessageMenu("Лишнее", "Удалить");
  release();
  await expect(anna.message("Лишнее").getByTitle(/Отправлено|Прочитано/)).toBeVisible();
  await anna.confirmDelete();
  await borisSeesOnly("Конец", "Лишнее");
});

test("файл, удалённый во время загрузки, никому не уходит", async () => {
  const sent: number[] = [];
  anna.page.on("request", (request) => sent.push(request.postDataBuffer()?.[1] ?? 0));
  const release = await holdRequest(anna.page, ClientWireOp.UploadMediaChunk);
  const letter = { name: "pismo.txt", mimeType: "text/plain", buffer: Buffer.from("текст") };
  await pickFiles(anna, "Документ", [letter]);
  await confirmSending(anna);
  await anna.message("pismo.txt").getByText("pismo.txt").click({ button: "right" });
  await anna.page.getByRole("button", { name: "Удалить", exact: true }).click();
  await anna.confirmDelete();
  const discarded = anna.page.waitForRequest(
    (request) => request.postDataBuffer()?.[1] === ClientWireOp.DiscardMediaUpload,
  );
  release();
  await discarded;
  expect(sent).not.toContain(ClientWireOp.SendChatMessage);
  await borisSeesOnly("Конец", "pismo.txt");
});

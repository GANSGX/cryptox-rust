// Закреплённые чаты: порядок и согласие между устройствами.
import assert from "node:assert/strict";
import { test } from "vitest";

const { PinnedChats } = await import("../src/lib/e2ee/pinnedChats.ts");
const { matchesChat, orderChats, withSavedTitle } = await import(
  "../src/modules/messaging/chatOrder.ts"
);

function device() {
  let saves = 0;
  const pins = new PinnedChats(() => {
    saves += 1;
  });
  return { pins, saves: () => saves };
}

test("новый закреплённый чат встаёт выше остальных", () => {
  const { pins, saves } = device();
  ["anna", "boris", "vera"].forEach((name) => pins.toggle(name));
  assert.deepEqual(pins.list(), ["vera", "boris", "anna"]);
  pins.toggle("boris");
  assert.deepEqual(pins.list(), ["vera", "anna"]);
  assert.equal(saves(), 4);
});

test("действует более поздний список, и открепление не отменяется", () => {
  const [phone, laptop] = [device(), device()];
  phone.pins.toggle("anna");
  const before = phone.pins.data();
  laptop.pins.merge(before);
  laptop.pins.toggle("anna");
  phone.pins.merge(laptop.pins.data());
  assert.deepEqual(phone.pins.list(), []);
  // Прежняя копия с диска или с сервера ничего не возвращает
  phone.pins.merge(before);
  assert.deepEqual(phone.pins.list(), []);
  assert.equal(phone.saves(), 1, "чужое изменение не сохраняется второй раз");
});

test("об изменении узнаёт экран, а без изменений список тот же самый", () => {
  const { pins } = device();
  let changes = 0;
  const stop = pins.subscribe(() => {
    changes += 1;
  });
  pins.toggle("anna");
  const shown = pins.list();
  pins.merge(pins.data());
  assert.equal(pins.list(), shown);
  stop();
  pins.toggle("boris");
  assert.equal(changes, 1);
});

const chat = (username, timestamp_ms, display_name = username) => ({
  username,
  display_name,
  last_message: timestamp_ms ? { timestamp_ms } : undefined,
});

test("закреплённые стоят первыми в своём порядке, остальные от новых к старым", () => {
  const chats = [chat("old", 1), chat("empty", 0), chat("new", 9), chat("pin2", 5), chat("pin1", 2)];
  const names = orderChats(chats, ["pin1", "gone", "pin2"]).map((item) => item.username);
  assert.deepEqual(names, ["pin1", "pin2", "new", "old", "empty"]);
});

test("чат находится по началу имени, фамилии и @имени", () => {
  const anna = chat("ann_p", 1, "Анна Петрова");
  for (const query of ["ан", "ПЕТ", "анна пет", "@ann", ""]) assert.ok(matchesChat(anna, query), query);
  for (const query of ["нна", "борис"]) assert.ok(!matchesChat(anna, query), query);
  assert.equal(withSavedTitle(anna, "ann_p").display_name, "Избранное");
  assert.equal(withSavedTitle(anna, "boris"), anna);
});

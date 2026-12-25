// Какие пароли приложение считает слишком простыми.
import assert from "node:assert/strict";
import { after, test } from "node:test";
import { loadModules } from "./modules.mjs";

const { load, close } = await loadModules();
after(close);
const { evaluatePasswordStrength } = await load("modules/auth/passwordPolicy.ts");
const { isEasyToGuess } = await load("modules/auth/commonPasswords.ts");
const isEasy = (password) => isEasyToGuess(password, ["Анна Орлова", "anna_orlova", "orlova@mail.ru"]);

test("слово с годом и знаком не проходит", () => {
  const weak =
    "Admin2024! Privet2024! Welcome2026! Cryptox2026! Password2024! Moscow2024! Moskva2024! " +
    "Kotik2024! Qwerty123! Vadim1990! Summer2025! Spartak1922! Gjhjkm2024! Ghbdtn2024! " +
    "Admin@2024 Orlova1990! Anna1990! Natasha1985! Yfnfif1985! Iloveyou2024! Qazwsx2024! " +
    "Masha2010!! Veronika Gjhjkm1!";
  const passed = weak.split(" ").filter((password) => !isEasy(password));
  assert.deepEqual(passed, []);
});

test("марка, город или фамилия с годом не проходят, даже если словарь их не знает", () => {
  const weak =
    "Telegram2026! Whatsapp2024! Sberbank2024! Tinkoff2024! Gazprom2024! Yandex2024! " +
    "Ekaterinburg1! Zelenogradsk7! Schwarzkopf1998! !Kuznetsoff24 HYUNDAI2020# 2024Lukoil! rosseti2023!!";
  assert.deepEqual(weak.split(" ").filter((password) => !isEasy(password)), []);
});

test("обычные хорошие пароли проходят", () => {
  const good = ["StrongPass#907", "kR7#vq2L", "Xk29!mdQ", "Sinij kit est 7 grush!", "correct horse battery"];
  assert.deepEqual(good.filter(isEasy), []);
});

test("случайные восемь знаков почти никогда не отклоняются", () => {
  const signs = "abcdefghijkmnpqrstuvwxyzABCDEFGHJKLMNPQRSTUVWXYZ23456789!#$%&*?@";
  const random = () =>
    Array.from(crypto.getRandomValues(new Uint32Array(8)), (n) => signs[n % signs.length]).join("");
  const refused = Array.from({ length: 1_000 }, random).filter(isEasy);
  assert.ok(refused.length < 50, `отклонено ${refused.length} из 1000`);
});

test("пароль принимается только латиницей", () => {
  const isValid = (password) => evaluatePasswordStrength(password).isPasswordFullyValid;
  assert.ok(isValid("kR7#vq2L"));
  for (const password of ["СинийКит#907", "kR7#vq2Lж", "kR7#vq2L\u00e9", "kR7#vq2L\u{1f600}"]) {
    assert.ok(!isValid(password), password);
    assert.match(evaluatePasswordStrength(password).missingRequirements[0], /только латиница/);
  }
});

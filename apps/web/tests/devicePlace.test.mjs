// Как в списке устройств написано место и сеть.
import assert from "node:assert/strict";
import { test } from "vitest";

const { networkName, placeName, placeSummary } = await import(
  "../src/modules/settings/devicePlace.ts"
);
const device = (known) => ({ city: "", country: "", is_local: false, is_vpn: false, ...known });

test("место пишется по-русски, а неизвестное остаётся пустым", () => {
  const home = device({ city: "Новосибирск", country: "RU" });
  assert.equal(placeSummary(home), "Новосибирск, Россия");
  assert.equal(networkName(home), "");
  assert.equal(placeSummary(device({ country: "NL" })), "Нидерланды");
  assert.equal(placeSummary(device({})), "");
  for (const country of ["nl", "?", "<b>", "NLD"]) {
    assert.equal(placeName(device({ country })), "", country);
  }
});

test("VPN и домашняя сеть названы прямо", () => {
  assert.equal(
    placeSummary(device({ country: "NL", is_vpn: true })),
    "Нидерланды, похоже на VPN",
  );
  assert.equal(placeSummary(device({ is_vpn: true })), "Похоже на VPN");
  assert.equal(networkName(device({ country: "NL", is_vpn: true })), "Похоже на VPN");
  assert.equal(placeSummary(device({ is_local: true })), "Локальная сеть");
  assert.equal(networkName(device({ is_local: true })), "Локальная сеть");
});

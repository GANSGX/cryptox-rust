import type { WireDevice } from "../../lib/protoWire";

const LOCAL_NETWORK = "Локальная сеть";
const LIKELY_VPN = "похоже на VPN";

const countries = new Intl.DisplayNames(["ru"], { type: "region" });

function countryName(code: string): string {
  // На непонятный код браузер отвечает ошибкой
  return /^[A-Z]{2}$/.test(code) ? (countries.of(code) ?? "") : "";
}

/** Например «Новосибирск, Россия». Пусто, если место неизвестно. */
export function placeName({ city, country }: WireDevice): string {
  return [city, countryName(country)].filter(Boolean).join(", ");
}

/** Необычное в сети устройства: домашняя сеть или VPN. */
export function networkName({ is_local, is_vpn }: WireDevice): string {
  if (is_local) return LOCAL_NETWORK;
  return is_vpn ? "Похоже на VPN" : "";
}

/** Место одной строкой для списка. */
export function placeSummary(device: WireDevice): string {
  if (device.is_local) return LOCAL_NETWORK;
  const place = placeName(device);
  if (!device.is_vpn) return place;
  return place ? `${place}, ${LIKELY_VPN}` : networkName(device);
}

import { ClientError } from "../errors";
import init, * as wasm from "./pkg/cryptox_e2ee_wasm";

export type Crypto = typeof wasm;
export type { Account, KeyLog, LogVerdict, SecureChat } from "./pkg/cryptox_e2ee_wasm";

let loading: Promise<Crypto> | undefined;

/** Загружает модуль шифрования. Он написан на Rust и проверен теми же тестами, что и сервер. */
export function loadCrypto(): Promise<Crypto> {
  loading ??= init({ module_or_path: "/e2ee.wasm" })
    .then(() => wasm)
    .catch(() => {
      loading = undefined;
      throw new ClientError("Модуль шифрования не загрузился. Обновите страницу", true);
    });
  return loading;
}

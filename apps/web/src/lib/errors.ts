/** Ошибка, текст которой можно показать человеку. */
export class ClientError extends Error {
  constructor(
    message: string,
    /** Сервер не ответил: запрос можно повторить. */
    readonly isOffline = false,
  ) {
    super(message);
  }
}

/** Ключи собеседника не те, что раньше. Писать и читать в таком чате нельзя. */
export class KeysChangedError extends ClientError {
  constructor(readonly username: string) {
    super(`Ключи @${username} подменены. Чат заблокирован`);
  }
}

/** Сообщение зашифровано на прежние ключи: их надо обновить и повторить. */
export class KeysOutdatedError extends ClientError {}

/** Модуль шифрования бросает строки, приложение `ClientError`, остальное человеку непонятно. */
export function errorText(err: unknown, fallback: string): string {
  if (typeof err === "string" && err) return err;
  return err instanceof ClientError && err.message ? err.message : fallback;
}

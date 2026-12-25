const MIN_DELAY_MS = 1_000;
export const MAX_DELAY_MS = 30_000;

/** Задержка растет с каждой неудачей. Случайная доля разводит клиентов после перезапуска сервера. */
export function retryDelayMs(failures: number): number {
  const base = Math.min(MAX_DELAY_MS, MIN_DELAY_MS * 2 ** Math.min(failures, 5));
  return base * (0.5 + Math.random() / 2);
}

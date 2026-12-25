import { useCallback, useEffect, useRef } from "react";
import { ClientError } from "../../lib/errors";
import { MAX_DELAY_MS, retryDelayMs } from "../../lib/retryDelay";

/** После такого затишья новый сбой не продолжает прежний. */
const CALM_MS = 2 * MAX_DELAY_MS;

/**
 * Событие сервера приходит один раз. Если данные по нему не загрузились из-за связи,
 * `catchUp` повторяется, пока не получится: иначе в переписке осталась бы дыра.
 */
export function useMissedUpdates(catchUp: () => void) {
  const catchUpRef = useRef(catchUp);
  catchUpRef.current = catchUp;
  const timerRef = useRef<number | undefined>(undefined);
  const failuresRef = useRef(0);
  const failedAtRef = useRef(0);

  useEffect(() => () => window.clearTimeout(timerRef.current), []);

  return useCallback((err: unknown) => {
    // Отказ сервера повтором не исправить
    const isOffline = err instanceof ClientError && err.isOffline;
    if (!isOffline || timerRef.current !== undefined) return;
    const now = Date.now();
    if (now - failedAtRef.current > CALM_MS) failuresRef.current = 0;
    failedAtRef.current = now;
    timerRef.current = window.setTimeout(() => {
      timerRef.current = undefined;
      catchUpRef.current();
    }, retryDelayMs(failuresRef.current));
    failuresRef.current += 1;
  }, []);
}

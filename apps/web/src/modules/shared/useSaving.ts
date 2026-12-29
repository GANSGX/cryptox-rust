import { useCallback, useState } from "react";
import { errorText } from "../../lib/errors";

/** Выполняет одно действие за раз и показывает, почему оно не удалось. */
export function useSaving() {
  const [isBusy, setIsBusy] = useState(false);
  const [error, setError] = useState("");

  /** `true`: действие выполнено. */
  const run = useCallback(async (action: () => Promise<void>): Promise<boolean> => {
    setIsBusy(true);
    setError("");
    try {
      await action();
      return true;
    } catch (err) {
      setError(errorText(err, "Не удалось сохранить, попробуйте ещё раз"));
      return false;
    } finally {
      setIsBusy(false);
    }
  }, []);

  return { isBusy, error, setError, run };
}

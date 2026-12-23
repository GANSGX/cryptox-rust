import { useCallback, useEffect, useRef, useState } from "react";

const NOTICE_MS = 3_200;

/** Короткое всплывающее сообщение, которое исчезает само. */
export function useNotice() {
  const [notice, setNotice] = useState<string | null>(null);
  const timerRef = useRef<number | undefined>(undefined);

  const showNotice = useCallback((message: string) => {
    if (!message) return;
    setNotice(message);
    window.clearTimeout(timerRef.current);
    timerRef.current = window.setTimeout(() => setNotice(null), NOTICE_MS);
  }, []);

  useEffect(() => () => window.clearTimeout(timerRef.current), []);

  return { notice, showNotice };
}

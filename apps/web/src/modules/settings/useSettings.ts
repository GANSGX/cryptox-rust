import { useCallback, useState } from "react";
import { useAccount } from "./useAccount";

export type SettingsScreen = "main" | "profile" | "password" | "devices";

/** Какой экран настроек открыт вместо списка чатов. */
export function useSettings(username: string) {
  const account = useAccount(username);
  const [screen, setScreen] = useState<SettingsScreen | null>(null);
  const [isLeaving, setIsLeaving] = useState(false);
  const { loadDevices } = account;

  const open = useCallback(
    (next: SettingsScreen) => {
      setScreen(next);
      void loadDevices();
    },
    [loadDevices],
  );

  /** Закрывает верхнее: вопрос о выходе, экран внутри настроек, затем сами настройки. */
  const back = useCallback(() => {
    if (isLeaving) setIsLeaving(false);
    else setScreen((shown) => (shown === "main" ? null : "main"));
  }, [isLeaving]);

  return { account, screen, isLeaving, setIsLeaving, open, back };
}

export type Settings = ReturnType<typeof useSettings>;

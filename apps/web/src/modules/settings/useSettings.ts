import { useCallback, useState } from "react";
import type { WireDevice } from "../../lib/protoWire";
import { useAccount } from "./useAccount";

export type SettingsScreen = "main" | "profile" | "password" | "devices" | "device";

/** Какой экран настроек открыт вместо списка чатов. */
export function useSettings(username: string) {
  const account = useAccount(username);
  const [opened, setScreen] = useState<SettingsScreen | null>(null);
  const [deviceId, setDeviceId] = useState("");
  const [isLeaving, setIsLeaving] = useState(false);
  const { loadDevices } = account;
  const device = account.devices?.devices.find(({ id }) => id.join() === deviceId);
  // Открытое устройство завершили: показывать больше нечего
  const screen = opened === "device" && !device ? "devices" : opened;

  const open = useCallback(
    (next: SettingsScreen) => {
      setScreen(next);
      void loadDevices();
    },
    [loadDevices],
  );

  const openDevice = useCallback(
    ({ id }: WireDevice) => {
      setDeviceId(id.join());
      open("device");
    },
    [open],
  );

  /** Закрывает верхнее: вопрос о выходе, экран внутри настроек, затем сами настройки. */
  const back = useCallback(() => {
    if (isLeaving) setIsLeaving(false);
    else if (screen === "device") setScreen("devices");
    else setScreen(screen === "main" ? null : "main");
  }, [isLeaving, screen]);

  return { account, screen, device, isLeaving, setIsLeaving, open, openDevice, back };
}

export type Settings = ReturnType<typeof useSettings>;

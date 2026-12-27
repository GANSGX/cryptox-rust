import { useCallback, useEffect, useRef, useState } from "react";
import {
  changeOwnName,
  endDevice,
  endOtherDevices,
  fetchDevices,
  fetchOwnName,
  type DeviceList,
} from "../../lib/accountApi";

/** Имя владельца и его устройства. Обновляются сами, когда их меняют на другом устройстве. */
export function useAccount(username: string) {
  const [name, setName] = useState(username);
  const [devices, setDevices] = useState<DeviceList | null>(null);
  /** Устройства спрашивают, только когда их впервые открыли. */
  const isListed = useRef(false);

  const loadDevices = useCallback(async () => {
    isListed.current = true;
    // Нет связи: прежний список остаётся до следующего обновления
    const list = await fetchDevices().catch(() => null);
    if (list) setDevices(list);
  }, []);

  const refresh = useCallback(() => {
    void fetchOwnName(true).then(setName);
    if (isListed.current) void loadDevices();
  }, [loadDevices]);

  useEffect(refresh, [refresh]);

  const rename = async (next: string) => setName(await changeOwnName(next));
  const end = async (id: Uint8Array) => {
    await endDevice(id);
    await loadDevices();
  };
  const endOthers = async () => {
    await endOtherDevices();
    await loadDevices();
  };

  return { username, name, devices, refresh, loadDevices, rename, end, endOthers };
}

export type OwnAccount = ReturnType<typeof useAccount>;

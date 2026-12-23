import { useEffect, useState } from "react";
import { KEYS_CHANGED_EVENT } from "../../lib/e2ee/keyLog";
import { currentSession } from "../../lib/e2ee/secureSession";
import { KeysChangedError } from "../../lib/errors";

/** Закрыт ли чат: сервер выдал не те ключи собеседника, что раньше. */
export function useIsChatBlocked(selectedPeer: string): boolean {
  const [blockedPeer, setBlockedPeer] = useState("");

  useEffect(() => {
    if (!selectedPeer) return undefined;
    let isStale = false;
    const inspect = async () => {
      try {
        await currentSession().chat(selectedPeer);
        if (!isStale) setBlockedPeer("");
      } catch (err) {
        if (!isStale) setBlockedPeer(err instanceof KeysChangedError ? selectedPeer : "");
      }
    };
    const reinspect = () => void inspect();
    reinspect();
    window.addEventListener(KEYS_CHANGED_EVENT, reinspect);
    return () => {
      isStale = true;
      window.removeEventListener(KEYS_CHANGED_EVENT, reinspect);
    };
  }, [selectedPeer]);

  return selectedPeer !== "" && blockedPeer === selectedPeer;
}

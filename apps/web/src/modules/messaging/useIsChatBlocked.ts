import { useEffect, useState } from "react";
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
    void inspect();
    return () => {
      isStale = true;
    };
  }, [selectedPeer]);

  return selectedPeer !== "" && blockedPeer === selectedPeer;
}

import { useCallback, useEffect, useState } from "react";
import { currentSession } from "../../lib/e2ee/secureSession";
import { KeysChangedError } from "../../lib/errors";

interface ChatSecurityState {
  peer: string;
  /** Сервер выдал не те ключи собеседника, что раньше. */
  isBlocked: boolean;
  safetyCode: string;
  isVerified: boolean;
}

const UNKNOWN: ChatSecurityState = {
  peer: "",
  isBlocked: false,
  safetyCode: "",
  isVerified: false,
};

/** Код безопасности открытого чата и защита от подмены ключей. */
export function useChatSecurity(selectedPeer: string) {
  const [state, setState] = useState<ChatSecurityState>(UNKNOWN);
  const [isOpen, setIsOpen] = useState(false);

  useEffect(() => {
    setIsOpen(false);
    if (!selectedPeer) return undefined;
    let isStale = false;
    const inspect = async () => {
      try {
        const session = currentSession();
        const chat = await session.chat(selectedPeer);
        if (isStale) return;
        setState({
          peer: selectedPeer,
          isBlocked: false,
          safetyCode: chat.safetyCode(),
          isVerified: session.pins.isVerified(selectedPeer),
        });
      } catch (err) {
        if (isStale) return;
        const isBlocked = err instanceof KeysChangedError;
        setState({ ...UNKNOWN, peer: selectedPeer, isBlocked });
      }
    };
    void inspect();
    return () => {
      isStale = true;
    };
  }, [selectedPeer]);

  const setVerified = useCallback(
    (isVerified: boolean) => {
      currentSession().pins.setVerified(selectedPeer, isVerified);
      setState((prev) => ({ ...prev, isVerified }));
    },
    [selectedPeer],
  );

  const current = state.peer === selectedPeer ? state : UNKNOWN;
  return {
    isBlocked: current.isBlocked,
    safetyCode: current.safetyCode,
    isVerified: current.isVerified,
    setVerified,
    isOpen,
    open: useCallback(() => setIsOpen(true), []),
    close: useCallback(() => setIsOpen(false), []),
  };
}

export type ChatSecurity = ReturnType<typeof useChatSecurity>;

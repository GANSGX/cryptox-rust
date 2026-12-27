import { useEffect, useRef } from "react";
import type { useChatMessageSearch } from "../search/useChatMessageSearch";
import type { useChatMessageActions } from "./useChatMessageActions";
import type { Forwarding } from "./useForwarding";

type Actions = ReturnType<typeof useChatMessageActions>;
type Search = ReturnType<typeof useChatMessageSearch>;

/** Escape закрывает верхний из открытых слоев, по одному за нажатие. */
function closeTopLayer(actions: Actions, search: Search, forwarding: Forwarding): void {
  const hasOpenResults =
    search.chatSearchOpen && search.searchDropdownOpen && search.chatSearchResults.length > 0;
  if (search.calendar.isOpen) search.calendar.setIsOpen(false);
  else if (actions.deleteModalMessage) actions.setDeleteModalMessage(null);
  else if (forwarding.isPicking) forwarding.stopPicking();
  else if (hasOpenResults) search.setSearchDropdownOpen(false);
  else if (search.chatSearchOpen) search.handleCloseChatSearch();
  else if (actions.editingMessage) actions.cancelEditing();
  else if (forwarding.message) forwarding.cancel();
  else if (actions.replyingToMessage) actions.setReplyingToMessage(null);
}

export function useEscapeKey(actions: Actions, search: Search, forwarding: Forwarding): void {
  const layersRef = useRef({ actions, search, forwarding });
  layersRef.current = { actions, search, forwarding };

  useEffect(() => {
    const handleKeyDown = (ev: KeyboardEvent) => {
      if (ev.key === "Escape") {
        const layers = layersRef.current;
        closeTopLayer(layers.actions, layers.search, layers.forwarding);
      }
    };
    window.addEventListener("keydown", handleKeyDown);
    return () => window.removeEventListener("keydown", handleKeyDown);
  }, []);
}

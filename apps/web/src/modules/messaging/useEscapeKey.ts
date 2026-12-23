import { useEffect, useRef } from "react";
import type { useChatMessageSearch } from "../search/useChatMessageSearch";
import type { useChatMessageActions } from "./useChatMessageActions";
import type { ChatSecurity } from "./useChatSecurity";

type Actions = ReturnType<typeof useChatMessageActions>;
type Search = ReturnType<typeof useChatMessageSearch>;

/** Escape закрывает верхний из открытых слоев, по одному за нажатие. */
function closeTopLayer(actions: Actions, search: Search, security: ChatSecurity): void {
  const hasOpenResults =
    search.chatSearchOpen && search.searchDropdownOpen && search.chatSearchResults.length > 0;
  if (security.isOpen) security.close();
  else if (search.calendar.isOpen) search.calendar.setIsOpen(false);
  else if (actions.deleteModalMessage) actions.setDeleteModalMessage(null);
  else if (actions.contextMenu) actions.setContextMenu(null);
  else if (hasOpenResults) search.setSearchDropdownOpen(false);
  else if (search.chatSearchOpen) search.handleCloseChatSearch();
  else if (actions.editingMessage) actions.cancelEditing();
  else if (actions.replyingToMessage) actions.setReplyingToMessage(null);
}

export function useEscapeKey(actions: Actions, search: Search, security: ChatSecurity): void {
  const layersRef = useRef({ actions, search, security });
  layersRef.current = { actions, search, security };

  useEffect(() => {
    const handleClick = () => layersRef.current.actions.setContextMenu(null);
    const handleKeyDown = (ev: KeyboardEvent) => {
      if (ev.key === "Escape") {
        const layers = layersRef.current;
        closeTopLayer(layers.actions, layers.search, layers.security);
      }
    };
    window.addEventListener("click", handleClick);
    window.addEventListener("keydown", handleKeyDown);
    return () => {
      window.removeEventListener("click", handleClick);
      window.removeEventListener("keydown", handleKeyDown);
    };
  }, []);
}

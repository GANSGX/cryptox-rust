import { useMemo } from "react";
import type { ServiceChat } from "../notices/loginNotices";
import type { PeerChatSummary } from "../shared/chatFormatters";
import { SERVICE_CHAT } from "../shared/serviceChat";
import { insertServiceChat, matchesChat } from "./chatOrder";
import type { useChatList } from "./useChatList";

/** Список чатов вместе со служебным. В поиске он виден, только если подходит. */
export function useChatsWithService(
  { visibleChats, pinnedNames, chatSummaries, isLoaded }: ReturnType<typeof useChatList>,
  service: ServiceChat | null,
  searchQuery: string,
) {
  return useMemo(() => {
    if (!service || !isLoaded) return { chats: visibleChats, summaries: chatSummaries };
    const summary: PeerChatSummary = {
      lastText: service.title,
      timestampMs: service.timeMs,
      isMine: false,
      isReadByPeer: false,
    };
    const summaries = { ...chatSummaries, [SERVICE_CHAT]: summary };
    if (!searchQuery.trim()) {
      return { chats: insertServiceChat(visibleChats, service, pinnedNames), summaries };
    }
    const isFound = matchesChat(service.chat, searchQuery);
    return { chats: isFound ? [service.chat, ...visibleChats] : visibleChats, summaries };
  }, [visibleChats, pinnedNames, chatSummaries, isLoaded, service, searchQuery]);
}

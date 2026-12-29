import { LoginState, type ClientDirectoryPeer, type WireLoginNotice } from "../../lib/protoWire";
import { SERVICE_CHAT, SERVICE_CHAT_TITLE } from "../shared/serviceChat";

export const LOGIN_TITLE = "Новый вход в аккаунт";

export const noticeId = (notice: WireLoginNotice) => notice.id.join(".");

/** Ответа хозяина нет, и на этом устройстве уведомление ещё не открывали. */
export function countUnread(notices: WireLoginNotice[], seen: string[]): number {
  const isUnread = (notice: WireLoginNotice) =>
    (notice.state === LoginState.Open || notice.state === LoginState.Left) &&
    !notice.is_own &&
    !seen.includes(noticeId(notice));
  return notices.filter(isUnread).length;
}

/** Служебный чат для списка. Пока входов не было, его нет. */
export function serviceChat(notices: WireLoginNotice[], unread: number) {
  const last = notices.at(-1);
  if (!last) return null;
  const chat: ClientDirectoryPeer = {
    username: SERVICE_CHAT,
    display_name: SERVICE_CHAT_TITLE,
    is_online: false,
    last_seen_ms: 0,
    unread_count: unread,
  };
  return { chat, title: LOGIN_TITLE, timeMs: last.created_ms };
}

export type ServiceChat = NonNullable<ReturnType<typeof serviceChat>>;

/** Что написать под сведениями о входе. */
export function noticeHint(notice: WireLoginNotice): string {
  const changePassword = "Если это были не вы, смените пароль.";
  if (notice.state === LoginState.Confirmed) return "Вы подтвердили, что это были вы.";
  if (notice.state === LoginState.Ended) return `Вход завершён. ${changePassword}`;
  if (notice.state === LoginState.Left) return `Устройство уже вышло. ${changePassword}`;
  if (notice.is_own) return "Это устройство.";
  if (notice.can_end) return "Если это не вы, завершите вход и смените пароль.";
  return "Ответить можно с устройства, на котором вы вошли раньше.";
}

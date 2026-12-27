import React from "react";
import { type ClientDecryptedMessageItem } from "../../lib/protoWire";

export interface PeerChatSummary {
  lastText: string;
  timestampMs: number;
  isMine: boolean;
  isReadByPeer: boolean;
}

export interface MessageContextMenuState {
  x: number;
  y: number;
  message: ClientDecryptedMessageItem;
}

export interface AppliedDateRange {
  fromMs: number;
  toMs: number;
  label: string;
}

const AVATAR_GRADIENTS = [
  "from-sky-500 to-blue-600",
  "from-violet-500 to-purple-600",
  "from-emerald-500 to-teal-600",
  "from-rose-500 to-pink-600",
  "from-amber-500 to-orange-600",
  "from-indigo-500 to-blue-700",
];

const GROUP_WINDOW_MS = 5 * 60 * 1000;

export const MONTH_NAMES_RU = [
  "Январь",
  "Февраль",
  "Март",
  "Апрель",
  "Май",
  "Июнь",
  "Июль",
  "Август",
  "Сентябрь",
  "Октябрь",
  "Ноябрь",
  "Декабрь",
];

export function avatarGradientFor(username: string): string {
  let hash = 0;
  for (let i = 0; i < username.length; i++) {
    hash = Math.trunc(hash * 31 + (username.codePointAt(i) ?? 0)) % 1000003;
  }
  return AVATAR_GRADIENTS[Math.abs(hash) % AVATAR_GRADIENTS.length];
}

export function getInitials(name: string): string {
  const parts = name.trim().split(/\s+/);
  if (parts.length >= 2) {
    return (parts[0][0] + parts[1][0]).toUpperCase();
  }
  return name.slice(0, 2).toUpperCase();
}

export function formatShortTime(ms: number): string {
  if (!ms) return "";
  const d = new Date(ms);
  return d.toLocaleTimeString("ru-RU", {
    hour: "2-digit",
    minute: "2-digit",
  });
}

/**
 * Короткий формат длительности для баббла чата: `0:05` или `2:53`.
 */
export function formatVoiceDurationShort(ms: number): string {
  const totalSeconds = Math.max(0, Math.floor(ms / 1000));
  const minutes = Math.floor(totalSeconds / 60);
  const seconds = totalSeconds % 60;
  return `${minutes}:${String(seconds).padStart(2, "0")}`;
}

export function stripVoiceEmojiPrefix(text: string): string {
  return text.replace(/^🎤\s*/, "");
}

/** Название фото, видео или гифки вместо имени файла. */
function mediaLabel(msg: ClientDecryptedMessageItem): string | null {
  if (msg.attachment_kind === "animation") return "GIF";
  if (msg.attachment_kind === "photo") {
    return msg.attachment_mime_type === "image/gif" ? "GIF" : "Фото";
  }
  if (msg.attachment_kind === "video") return "Видео";
  return null;
}

/** Рисуется ли вложение картинкой, а не строкой с именем файла. */
export function isVisualMedia(msg: ClientDecryptedMessageItem): boolean {
  const kind = msg.attachment_media_id ? msg.attachment_kind : undefined;
  return kind === "photo" || kind === "video" || kind === "animation";
}

export function formatMessageSummaryLabel(
  msg: ClientDecryptedMessageItem
): string {
  if (msg.voice_media_id) {
    return `Голосовое сообщение (${formatVoiceDurationShort(msg.voice_duration_ms ?? 0)})`;
  }
  if (msg.attachment_media_id) {
    const caption = msg.decrypted_text.trim();
    const baseName = mediaLabel(msg) ?? (msg.attachment_file_name || "Файл");
    return caption ? `${baseName} · ${caption}` : baseName;
  }
  return stripVoiceEmojiPrefix(msg.decrypted_text);
}

export function isSameCalendarDay(tsA: number, tsB: number): boolean {
  if (!tsA || !tsB) return false;
  const a = new Date(tsA);
  const b = new Date(tsB);
  return (
    a.getFullYear() === b.getFullYear() &&
    a.getMonth() === b.getMonth() &&
    a.getDate() === b.getDate()
  );
}

export function formatDateSeparatorLabel(tsMs: number): string {
  if (!tsMs) return "Сегодня";
  const target = new Date(tsMs);
  const now = new Date();
  if (isSameCalendarDay(tsMs, now.getTime())) {
    return "Сегодня";
  }
  const yesterday = new Date(now);
  yesterday.setDate(now.getDate() - 1);
  if (isSameCalendarDay(tsMs, yesterday.getTime())) {
    return "Вчера";
  }
  const sameYear = target.getFullYear() === now.getFullYear();
  return target.toLocaleDateString(
    "ru-RU",
    sameYear
      ? { day: "numeric", month: "long" }
      : { day: "numeric", month: "long", year: "numeric" }
  );
}

export function isGroupedWithAdjacent(
  a: ClientDecryptedMessageItem | undefined,
  b: ClientDecryptedMessageItem | undefined
): boolean {
  if (!a || !b) return false;
  if (a.sender_username !== b.sender_username) return false;
  if (!isSameCalendarDay(a.timestamp_ms, b.timestamp_ms)) return false;
  return Math.abs(b.timestamp_ms - a.timestamp_ms) <= GROUP_WINDOW_MS;
}

export function getBubbleShapeClasses(
  isMine: boolean,
  isFirstInGroup: boolean,
  isLastInGroup: boolean
): string {
  if (isMine) {
    const topRight = isFirstInGroup ? "rounded-tr-[18px]" : "rounded-tr-[6px]";
    const bottomRight = isLastInGroup ? "rounded-br-[4px]" : "rounded-br-[6px]";
    return `rounded-l-[18px] ${topRight} ${bottomRight}`;
  }
  const topLeft = isFirstInGroup ? "rounded-tl-[18px]" : "rounded-tl-[6px]";
  const bottomLeft = isLastInGroup ? "rounded-bl-[4px]" : "rounded-bl-[6px]";
  return `rounded-r-[18px] ${topLeft} ${bottomLeft}`;
}

export function getReplyQuoteClasses(isMine: boolean, isDark: boolean): string {
  if (isMine) {
    return "border-sky-300 bg-sky-950/35 hover:bg-sky-950/50";
  }
  if (isDark) {
    return "border-sky-400 bg-zinc-800/70 hover:bg-zinc-800";
  }
  return "border-sky-500 bg-sky-50 hover:bg-sky-100/80";
}

export function formatSearchResultDate(tsMs: number): string {
  if (!tsMs) return "";
  const now = new Date();
  if (isSameCalendarDay(tsMs, now.getTime())) {
    return new Date(tsMs).toLocaleTimeString("ru-RU", {
      hour: "2-digit",
      minute: "2-digit",
    });
  }
  const d = new Date(tsMs);
  const sameYear = d.getFullYear() === now.getFullYear();
  return d.toLocaleDateString(
    "ru-RU",
    sameYear
      ? { day: "numeric", month: "short" }
      : { day: "numeric", month: "short", year: "2-digit" }
  );
}

export function renderHighlightedSnippet(
  text: string,
  query: string
): React.ReactNode {
  const clean = query.trim();
  if (!clean) return text;
  const lowerText = text.toLowerCase();
  const lowerQuery = clean.toLowerCase();
  const idx = lowerText.indexOf(lowerQuery);
  if (idx === -1) return text;
  const start = Math.max(0, idx - 24);
  const prefix = start > 0 ? "…" : "";
  const before = text.slice(start, idx);
  const match = text.slice(idx, idx + clean.length);
  const after = text.slice(idx + clean.length);
  return React.createElement(
    React.Fragment,
    null,
    prefix,
    before,
    React.createElement(
      "span",
      { className: "font-semibold text-sky-400" },
      match
    ),
    after
  );
}

export function buildCalendarDays(
  year: number,
  month: number
): Array<Date | null> {
  const firstDay = new Date(year, month, 1);
  const daysInMonth = new Date(year, month + 1, 0).getDate();
  const startOffset = (firstDay.getDay() + 6) % 7;
  const cells: Array<Date | null> = [];
  for (let i = 0; i < startOffset; i++) {
    cells.push(null);
  }
  for (let d = 1; d <= daysInMonth; d++) {
    cells.push(new Date(year, month, d));
  }
  return cells;
}

export function getCalendarDayCellClasses(
  isSelectedBoundary: boolean,
  inRange: boolean,
  isWeekend: boolean,
  isDark: boolean
): string {
  if (isSelectedBoundary) {
    return "bg-sky-500 text-white shadow-sm";
  }
  if (inRange) {
    return "bg-sky-500/20 text-sky-300";
  }
  if (isWeekend) {
    return "text-rose-400/85 hover:bg-white/[0.07]";
  }
  if (isDark) {
    return "text-zinc-200 hover:bg-white/[0.07]";
  }
  return "text-zinc-800 hover:bg-zinc-100";
}

export function getSearchRowHoverClasses(
  isActiveMatch: boolean,
  isDark: boolean
): string {
  if (isActiveMatch) {
    return "text-inherit";
  }
  if (isDark) {
    return "hover:bg-white/[0.05]";
  }
  return "hover:bg-zinc-100/90";
}

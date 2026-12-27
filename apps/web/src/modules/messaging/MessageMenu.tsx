import React from "react";
import { Copy, Forward, Pencil, Reply, Trash2 } from "lucide-react";
import type { ClientDecryptedMessageItem } from "../../lib/protoWire";
import { ContextMenu, type MenuItem, type MenuPosition } from "../shared/ContextMenu";
import { isPendingId } from "../shared/messageList";

export interface MessageMenuState extends MenuPosition {
  message: ClientDecryptedMessageItem;
}

type MessageAction = (msg: ClientDecryptedMessageItem) => void;

export interface MessageMenuProps {
  isDark: boolean;
  activeUsername: string;
  menu: MessageMenuState | null;
  onClose: () => void;
  onReply: MessageAction;
  onEdit: MessageAction;
  onCopyText: MessageAction;
  onForward: MessageAction;
  onDelete: MessageAction;
}

/** Чужие слова править нельзя, даже если переслал их сам. */
export function isEditable(msg: ClientDecryptedMessageItem, me: string): boolean {
  const isOwn = msg.sender_username === me && !msg.forwarded_from;
  return isOwn && !msg.voice_media_id && !isPendingId(msg.message_id) && !msg.is_undecryptable;
}

const isForwardable = (msg: ClientDecryptedMessageItem) =>
  !isPendingId(msg.message_id) && !msg.is_undecryptable;

const hasText = (msg: ClientDecryptedMessageItem) =>
  !msg.voice_media_id && msg.decrypted_text.trim() !== "";

export const MessageMenu: React.FC<MessageMenuProps> = ({
  isDark,
  activeUsername,
  menu,
  onClose,
  onReply,
  onEdit,
  onCopyText,
  onForward,
  onDelete,
}) => {
  const items: MenuItem[] = [];
  if (menu) {
    const { message } = menu;
    const add = (label: string, icon: MenuItem["icon"], action: MessageAction, isDanger = false) =>
      items.push({ label, icon, isDanger, onSelect: () => action(message) });
    add("Ответить", Reply, onReply);
    if (isEditable(message, activeUsername)) add("Изменить", Pencil, onEdit);
    if (hasText(message)) add("Копировать текст", Copy, onCopyText);
    if (isForwardable(message)) add("Переслать", Forward, onForward);
    add("Удалить", Trash2, onDelete, true);
  }
  return <ContextMenu isDark={isDark} position={menu} items={items} onClose={onClose} />;
};

import React, { useRef, useState } from "react";
import { deleteMessage, editMessage, sendMessage } from "../../lib/chatApi";
import { errorText } from "../../lib/errors";
import type { ClientDecryptedMessageItem } from "../../lib/protoWire";
import { type MessageContextMenuState } from "../shared/chatFormatters";
import { createPendingMessage, isPendingId, replyFields } from "../shared/messageList";
import type { ChatSync } from "./useRealtimeChatSync";

export interface UseChatMessageActionsParams {
  activeUsername: string;
  selectedPeer: string;
  playingVoiceMediaId: string;
  onCloseVoicePlayer: () => void;
  sync: ChatSync;
  onError: (message: string) => void;
}

export function useChatMessageActions({
  activeUsername,
  selectedPeer,
  playingVoiceMediaId,
  onCloseVoicePlayer,
  sync,
  onError,
}: UseChatMessageActionsParams) {
  const [messageInput, setMessageInput] = useState<string>("");
  const [openedMenu, setContextMenu] =
    useState<MessageContextMenuState | null>(null);
  const [deleteModalMessage, setDeleteModalMessage] =
    useState<ClientDecryptedMessageItem | null>(null);
  const [deleteForEveryone, setDeleteForEveryone] = useState<boolean>(true);
  const [replyTarget, setReplyingToMessage] =
    useState<ClientDecryptedMessageItem | null>(null);
  const [editingMessage, setEditingMessage] =
    useState<ClientDecryptedMessageItem | null>(null);
  const [copiedToastVisible, setCopiedToastVisible] = useState<boolean>(false);

  // Меню и ответ могли открыть, пока сообщение ещё отправлялось
  const { latest } = sync.history;
  const contextMenu = openedMenu && { ...openedMenu, message: latest(openedMenu.message) };
  const replyingToMessage = replyTarget && latest(replyTarget);

  const selectedPeerRef = useRef(selectedPeer);
  selectedPeerRef.current = selectedPeer;
  const draftsRef = useRef<Record<string, string>>({});
  const messageInputRef = useRef<HTMLInputElement | null>(null);

  const cancelEditing = () => {
    setEditingMessage(null);
    setMessageInput(draftsRef.current[selectedPeer] ?? "");
  };

  const handleMessageContextMenu = (
    e: React.MouseEvent,
    msg: ClientDecryptedMessageItem,
  ) => {
    e.preventDefault();
    e.stopPropagation();
    const menuWidth = 208;
    const isMineText =
      msg.sender_username === activeUsername && !msg.voice_media_id;
    let menuHeight = 140;
    if (msg.voice_media_id) {
      menuHeight = 96;
    } else if (isMineText) {
      menuHeight = 176;
    }
    setContextMenu({
      x: Math.max(16, Math.min(e.clientX, window.innerWidth - menuWidth - 16)),
      y: Math.max(
        16,
        Math.min(e.clientY, window.innerHeight - menuHeight - 16),
      ),
      message: msg,
    });
  };

  const handleStartReply = (msg: ClientDecryptedMessageItem) => {
    setContextMenu(null);
    setEditingMessage(null);
    setReplyingToMessage(msg);
    window.setTimeout(() => messageInputRef.current?.focus(), 10);
  };

  const handleCopyMessageText = (msg: ClientDecryptedMessageItem) => {
    setContextMenu(null);
    if (navigator.clipboard) {
      navigator.clipboard
        .writeText(msg.decrypted_text)
        .then(() => {
          setCopiedToastVisible(true);
          window.setTimeout(() => setCopiedToastVisible(false), 1800);
        })
        .catch(() => {});
    }
  };

  const handleStartEdit = (msg: ClientDecryptedMessageItem) => {
    setContextMenu(null);
    if (msg.sender_username !== activeUsername || msg.voice_media_id) return;
    if (isPendingId(msg.message_id) || msg.is_undecryptable) return;
    setReplyingToMessage(null);
    setEditingMessage(msg);
    setMessageInput(msg.decrypted_text);
    window.setTimeout(() => messageInputRef.current?.focus(), 10);
  };

  const handleConfirmDeleteMessage = async () => {
    const msg = deleteModalMessage && latest(deleteModalMessage);
    const forEveryone = deleteForEveryone;
    setDeleteModalMessage(null);
    const peer = selectedPeer;
    if (!msg || !peer) return;

    if (replyingToMessage?.message_id === msg.message_id) {
      setReplyingToMessage(null);
    }
    if (editingMessage?.message_id === msg.message_id) {
      cancelEditing();
    }
    if (msg.voice_media_id && msg.voice_media_id === playingVoiceMediaId) {
      onCloseVoicePlayer();
    }

    sync.history.removeMessage(peer, msg.message_id);
    if (isPendingId(msg.message_id)) {
      sync.sending.cancelSending(peer, msg.message_id, forEveryone);
      return;
    }
    try {
      await deleteMessage(peer, msg.message_id, forEveryone);
    } catch (err) {
      onError(errorText(err, "Не удалось удалить сообщение"));
      // Сообщение осталось на сервере: возвращаем его в ленту
      void sync.history.loadLatest(peer, { wholeFeed: true });
    }
  };

  /** Возвращает текст в поле ввода, если пользователь не успел начать новый. */
  const restoreInput = (peer: string, text: string) => {
    draftsRef.current[peer] = draftsRef.current[peer] || text;
    if (selectedPeerRef.current === peer) {
      setMessageInput((current) => current || text);
    }
  };

  const submitEdit = async (peer: string, target: ClientDecryptedMessageItem, text: string) => {
    cancelEditing();
    if (text === target.decrypted_text) return;
    // После неудачной правки в ленте уже свежая версия: менять надо ее, а не прежнюю
    const shown = sync.history.messages.find((m) => m.message_id === target.message_id);
    sync.history.replaceText(peer, target.message_id, text);
    try {
      await editMessage(peer, shown ?? target, text);
      return;
    } catch (err) {
      onError(errorText(err, "Не удалось изменить сообщение"));
    }
    if (selectedPeerRef.current === peer) {
      setEditingMessage(target);
      setMessageInput(text);
    }
    void sync.history.loadLatest(peer, { wholeFeed: true });
  };

  const submitNew = async (peer: string, text: string) => {
    const reply = replyingToMessage;
    const pending = createPendingMessage(activeUsername, reply, { decrypted_text: text });
    setMessageInput("");
    delete draftsRef.current[peer];
    setReplyingToMessage(null);
    sync.sending.beginSending(peer, pending);
    try {
      const sentId = await sendMessage(peer, { decrypted_text: text, ...replyFields(reply) });
      void sync.sending.finishSending(peer, pending.message_id, sentId);
    } catch (err) {
      const reason = errorText(err, "Не удалось отправить сообщение");
      sync.sending.failSending(peer, pending.message_id, reason);
      if (!sync.sending.isCancelled(pending.message_id)) restoreInput(peer, text);
    }
  };

  const handleSendMessage = async (e: React.FormEvent) => {
    e.preventDefault();
    const text = messageInput.trim();
    if (!text || !selectedPeer) return;
    if (editingMessage) await submitEdit(selectedPeer, editingMessage, text);
    else await submitNew(selectedPeer, text);
  };

  /** При смене чата в поле ввода остается черновик именно этого собеседника. */
  const resetCompose = () => {
    setContextMenu(null);
    setReplyingToMessage(null);
    setEditingMessage(null);
    setMessageInput(draftsRef.current[selectedPeer] ?? "");
  };

  const handleInputTyping = (val: string) => {
    setMessageInput(val);
    if (!editingMessage) draftsRef.current[selectedPeer] = val;
    if (selectedPeer) {
      sync.sendTypingSignal(selectedPeer);
    }
  };

  return {
    messageInput,
    setMessageInput,
    messageInputRef,
    contextMenu,
    setContextMenu,
    deleteModalMessage,
    setDeleteModalMessage,
    deleteForEveryone,
    setDeleteForEveryone,
    replyingToMessage,
    setReplyingToMessage,
    editingMessage,
    setEditingMessage,
    copiedToastVisible,
    handleMessageContextMenu,
    handleStartReply,
    handleCopyMessageText,
    handleStartEdit,
    handleConfirmDeleteMessage,
    handleSendMessage,
    handleInputTyping,
    cancelEditing,
    resetCompose,
  };
}

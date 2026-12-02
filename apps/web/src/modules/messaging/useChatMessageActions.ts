import React, { useRef, useState } from "react";
import {
  callClientWireProtobuf,
  ClientWireOp,
  type ClientDecryptedMessageItem,
} from "../../lib/protoWire";
import {
  formatMessageSummaryLabel,
  type MessageContextMenuState,
  type PeerChatSummary,
} from "./chatFormatters";

export interface UseChatMessageActionsParams {
  activeUsername: string;
  selectedPeer: string;
  playingVoiceMediaId: string;
  onCloseVoicePlayer: () => void;
  setActiveChatPeers: React.Dispatch<React.SetStateAction<string[]>>;
  setMessages: React.Dispatch<
    React.SetStateAction<ClientDecryptedMessageItem[]>
  >;
  setChatSummaries: React.Dispatch<
    React.SetStateAction<Record<string, PeerChatSummary>>
  >;
  loadChatHistory: (peer: string, resetScroll?: boolean) => Promise<void>;
  sendWsTypingSignal: (peer: string, inputLen: number) => void;
}

export function useChatMessageActions({
  activeUsername,
  selectedPeer,
  playingVoiceMediaId,
  onCloseVoicePlayer,
  setActiveChatPeers,
  setMessages,
  setChatSummaries,
  loadChatHistory,
  sendWsTypingSignal,
}: UseChatMessageActionsParams) {
  const [messageInput, setMessageInput] = useState<string>("");
  const [contextMenu, setContextMenu] =
    useState<MessageContextMenuState | null>(null);
  const [deleteModalMessage, setDeleteModalMessage] =
    useState<ClientDecryptedMessageItem | null>(null);
  const [deleteForEveryone, setDeleteForEveryone] = useState<boolean>(true);
  const [replyingToMessage, setReplyingToMessage] =
    useState<ClientDecryptedMessageItem | null>(null);
  const [editingMessage, setEditingMessage] =
    useState<ClientDecryptedMessageItem | null>(null);
  const [copiedToastVisible, setCopiedToastVisible] = useState<boolean>(false);

  const messageInputRef = useRef<HTMLInputElement | null>(null);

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
    setReplyingToMessage(null);
    setEditingMessage(msg);
    setMessageInput(msg.decrypted_text);
    window.setTimeout(() => messageInputRef.current?.focus(), 10);
  };

  const handleConfirmDeleteMessage = async () => {
    const msg = deleteModalMessage;
    const forEveryone = deleteForEveryone;
    setDeleteModalMessage(null);
    const peer = selectedPeer;
    if (!msg || !peer) return;

    if (replyingToMessage?.message_id_short === msg.message_id_short) {
      setReplyingToMessage(null);
    }
    if (editingMessage?.message_id_short === msg.message_id_short) {
      setEditingMessage(null);
      setMessageInput("");
    }
    if (msg.voice_media_id && msg.voice_media_id === playingVoiceMediaId) {
      onCloseVoicePlayer();
    }

    setMessages((prev) => {
      const filtered = prev.filter(
        (item) => item.message_id_short !== msg.message_id_short,
      );
      const last = filtered[filtered.length - 1];
      setChatSummaries((prevSum) => ({
        ...prevSum,
        [peer]: {
          lastText: last ? formatMessageSummaryLabel(last) : "",
          timestampMs: last ? last.timestamp_ms : 0,
          isMine: last ? last.sender_username === activeUsername : false,
          isReadByPeer: last ? last.is_read_by_peer : false,
        },
      }));
      return filtered;
    });

    if (!msg.message_id_short.startsWith("opt-")) {
      const resp = await callClientWireProtobuf({
        op: ClientWireOp.DeleteChatMessage,
        caller_username: activeUsername,
        peer_username: peer,
        target_message_id_short: msg.message_id_short,
        delete_for_everyone: forEveryone,
      });
      if (resp.ok) {
        void loadChatHistory(peer, false);
      }
    }
  };

  const handleSendMessage = async (e: React.FormEvent) => {
    e.preventDefault();
    const text = messageInput.trim();
    const peer = selectedPeer;
    if (!text || !peer) return;

    if (editingMessage) {
      const targetMsg = editingMessage;
      setEditingMessage(null);
      setMessageInput("");
      setMessages((prev) =>
        prev.map((item) =>
          item.message_id_short === targetMsg.message_id_short
            ? { ...item, decrypted_text: text, is_edited: true }
            : item,
        ),
      );
      if (!targetMsg.message_id_short.startsWith("opt-")) {
        const editResp = await callClientWireProtobuf({
          op: ClientWireOp.EditChatMessage,
          caller_username: activeUsername,
          peer_username: peer,
          target_message_id_short: targetMsg.message_id_short,
          plaintext_message: text,
        });
        if (editResp.ok) {
          void loadChatHistory(peer, false);
        }
      }
      return;
    }

    const nowMs = Date.now();
    const currentReply = replyingToMessage;
    setMessageInput("");
    setReplyingToMessage(null);
    setActiveChatPeers((prev) =>
      prev.includes(peer) ? prev : [peer, ...prev],
    );

    const replyIdShort = currentReply?.message_id_short ?? "";
    const replySender = currentReply?.sender_username ?? "";
    const replyText = currentReply
      ? formatMessageSummaryLabel(currentReply)
      : "";

    setMessages((prev) => [
      ...prev,
      {
        sender_username: activeUsername,
        ratchet_step: prev.length + 1,
        message_id_short: `opt-${nowMs}`,
        timestamp_ms: nowMs,
        is_read_by_peer: false,
        decrypted_text: text,
        wire_bytes_len: text.length,
        nonce_hex: "",
        ciphertext_hex: "",
        signature_hex_short: "",
        reply_to_message_id_short: replyIdShort,
        reply_to_sender: replySender,
        reply_to_text: replyText,
        is_edited: false,
      },
    ]);
    setChatSummaries((prev) => ({
      ...prev,
      [peer]: {
        lastText: text,
        timestampMs: nowMs,
        isMine: true,
        isReadByPeer: false,
      },
    }));

    const resp = await callClientWireProtobuf({
      op: ClientWireOp.SendChatMessage,
      caller_username: activeUsername,
      peer_username: peer,
      plaintext_message: text,
      reply_to_message_id_short: replyIdShort,
      reply_to_sender: replySender,
      reply_to_text: replyText,
    });
    if (resp.ok) {
      void loadChatHistory(peer, false);
    }
  };

  const handleInputTyping = (val: string) => {
    setMessageInput(val);
    if (selectedPeer) {
      sendWsTypingSignal(selectedPeer, val.length);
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
  };
}

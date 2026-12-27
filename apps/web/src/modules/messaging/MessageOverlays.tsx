import React from "react";
import { createPortal } from "react-dom";
import { AnimatePresence, motion } from "framer-motion";
import { Copy, Pencil, Reply, Trash2 } from "lucide-react";
import { type ClientDecryptedMessageItem } from "../../lib/protoWire";
import { cn } from "../../lib/utils";
import { type MessageContextMenuState } from "../shared/chatFormatters";
import { isPendingId } from "../shared/messageList";
import { DeleteMessageModal } from "./DeleteMessageModal";

export interface MessageOverlaysProps {
  isDark: boolean;
  activeUsername: string;
  copiedToastVisible: boolean;
  contextMenu: MessageContextMenuState | null;
  deleteModalMessage: ClientDecryptedMessageItem | null;
  deleteForEveryone: boolean;
  onStartReply: (msg: ClientDecryptedMessageItem) => void;
  onStartEdit: (msg: ClientDecryptedMessageItem) => void;
  onCopyText: (msg: ClientDecryptedMessageItem) => void;
  onOpenDeleteModal: (msg: ClientDecryptedMessageItem) => void;
  onCloseDeleteModal: () => void;
  onChangeDeleteForEveryone: (checked: boolean) => void;
  onConfirmDelete: () => void;
}

export const MessageOverlays: React.FC<MessageOverlaysProps> = ({
  isDark,
  activeUsername,
  copiedToastVisible,
  contextMenu,
  deleteModalMessage,
  deleteForEveryone,
  onStartReply,
  onStartEdit,
  onCopyText,
  onOpenDeleteModal,
  onCloseDeleteModal,
  onChangeDeleteForEveryone,
  onConfirmDelete,
}) => (
  <>
    <AnimatePresence>
      {copiedToastVisible && (
        <motion.div
          key="copied-toast"
          initial={{ opacity: 0, y: -10, scale: 0.92 }}
          animate={{ opacity: 1, y: 0, scale: 1 }}
          exit={{ opacity: 0, y: -10, scale: 0.92 }}
          transition={{ duration: 0.16 }}
          className={cn(
            "pointer-events-none absolute top-20 left-1/2 z-30 -translate-x-1/2 rounded-full border px-4 py-1.5 text-xs font-medium shadow-xl backdrop-blur-xl",
            isDark
              ? "border-zinc-700/80 bg-[#1c1c26]/95 text-zinc-100"
              : "border-zinc-200 bg-white/95 text-zinc-800"
          )}
        >
          Текст скопирован в буфер обмена
        </motion.div>
      )}
    </AnimatePresence>

    <AnimatePresence>
      {contextMenu && (
        <motion.div
          key="msg-context-menu"
          initial={{ opacity: 0, scale: 0.92, y: 4 }}
          animate={{ opacity: 1, scale: 1, y: 0 }}
          exit={{ opacity: 0, scale: 0.94, y: 4 }}
          transition={{
            type: "spring",
            stiffness: 460,
            damping: 28,
            mass: 0.55,
          }}
          style={{ left: contextMenu.x, top: contextMenu.y }}
          onClick={(ev) => ev.stopPropagation()}
          className={cn(
            "fixed z-50 w-[208px] overflow-hidden rounded-[14px] border p-1 shadow-2xl backdrop-blur-2xl",
            isDark
              ? "border-zinc-800/85 bg-[#1c1c24]/95 text-zinc-100"
              : "border-zinc-200/90 bg-white/95 text-zinc-800"
          )}
        >
          <button
            type="button"
            onClick={() => onStartReply(contextMenu.message)}
            className={cn(
              "flex w-full items-center gap-3.5 rounded-[10px] px-3 py-[7px] text-left text-[14px] font-medium transition-colors cursor-pointer",
              isDark ? "hover:bg-white/[0.08]" : "hover:bg-zinc-100"
            )}
          >
            <Reply
              className={cn(
                "h-[18px] w-[18px] shrink-0 stroke-[1.8]",
                isDark ? "text-zinc-200" : "text-zinc-700"
              )}
            />
            <span>Ответить</span>
          </button>

          {contextMenu.message.sender_username === activeUsername &&
            !contextMenu.message.voice_media_id &&
            !isPendingId(contextMenu.message.message_id) &&
            !contextMenu.message.is_undecryptable && (
              <button
                type="button"
                onClick={() => onStartEdit(contextMenu.message)}
                className={cn(
                  "flex w-full items-center gap-3.5 rounded-[10px] px-3 py-[7px] text-left text-[14px] font-medium transition-colors cursor-pointer",
                  isDark ? "hover:bg-white/[0.08]" : "hover:bg-zinc-100"
                )}
              >
                <Pencil
                  className={cn(
                    "h-[18px] w-[18px] shrink-0 stroke-[1.8]",
                    isDark ? "text-zinc-200" : "text-zinc-700"
                  )}
                />
                <span>Изменить</span>
              </button>
            )}

          {!contextMenu.message.voice_media_id &&
            Boolean(contextMenu.message.decrypted_text.trim()) && (
              <button
                type="button"
                onClick={() => onCopyText(contextMenu.message)}
                className={cn(
                  "flex w-full items-center gap-3.5 rounded-[10px] px-3 py-[7px] text-left text-[14px] font-medium transition-colors cursor-pointer",
                  isDark ? "hover:bg-white/[0.08]" : "hover:bg-zinc-100"
                )}
              >
                <Copy
                  className={cn(
                    "h-[18px] w-[18px] shrink-0 stroke-[1.8]",
                    isDark ? "text-zinc-200" : "text-zinc-700"
                  )}
                />
                <span>Копировать текст</span>
              </button>
            )}

          <button
            type="button"
            onClick={() => onOpenDeleteModal(contextMenu.message)}
            className={cn(
              "flex w-full items-center gap-3.5 rounded-[10px] px-3 py-[7px] text-left text-[14px] font-medium transition-colors cursor-pointer",
              isDark
                ? "text-rose-400 hover:bg-rose-500/12"
                : "text-rose-600 hover:bg-rose-50"
            )}
          >
            <Trash2 className="h-[18px] w-[18px] shrink-0 stroke-[1.8]" />
            <span>Удалить</span>
          </button>
        </motion.div>
      )}
    </AnimatePresence>

    {/* Внутри чата окно оказалось бы под списком чатов */}
    {createPortal(
      <DeleteMessageModal
        isDark={isDark}
        isOpen={deleteModalMessage !== null}
        forEveryone={deleteForEveryone}
        onChangeForEveryone={onChangeDeleteForEveryone}
        onCancel={onCloseDeleteModal}
        onConfirm={onConfirmDelete}
      />,
      document.body
    )}
  </>
);

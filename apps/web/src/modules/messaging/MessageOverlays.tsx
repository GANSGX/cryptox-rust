import React from "react";
import { createPortal } from "react-dom";
import { AnimatePresence, motion } from "framer-motion";
import { Copy, Pencil, Reply, Trash2 } from "lucide-react";
import { type ClientDecryptedMessageItem } from "../../lib/protoWire";
import { cn } from "../../lib/utils";
import { type MessageContextMenuState } from "../shared/chatFormatters";
import { isPendingId } from "../shared/messageList";

export interface MessageOverlaysProps {
  isDark: boolean;
  activeUsername: string;
  peerDisplayName: string;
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
  peerDisplayName,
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
      <AnimatePresence>
        {deleteModalMessage && (
          <motion.div
            key="delete-confirm-backdrop"
            initial={{ opacity: 0 }}
            animate={{ opacity: 1 }}
            exit={{ opacity: 0 }}
            transition={{ duration: 0.15 }}
            onClick={onCloseDeleteModal}
            className="fixed inset-0 z-50 flex items-center justify-center bg-black/55 px-4 backdrop-blur-xs"
          >
            <motion.div
              initial={{ opacity: 0, scale: 0.92, y: 8 }}
              animate={{ opacity: 1, scale: 1, y: 0 }}
              exit={{ opacity: 0, scale: 0.94, y: 8 }}
              transition={{
                type: "spring",
                stiffness: 440,
                damping: 30,
                mass: 0.6,
              }}
              onClick={(ev) => ev.stopPropagation()}
              className={cn(
                "w-full max-w-[340px] rounded-2xl border p-5 shadow-2xl",
                isDark
                  ? "border-zinc-800/90 bg-[#17212b] text-zinc-100"
                  : "border-zinc-200 bg-white text-zinc-900"
              )}
            >
              <h3 className="text-[16px] font-semibold">Удалить сообщение</h3>
              <p
                className={cn(
                  "mt-2 text-[13.5px] leading-relaxed",
                  isDark ? "text-zinc-300" : "text-zinc-600"
                )}
              >
                Вы точно хотите удалить это сообщение?
              </p>

              <label className="mt-4 flex items-center gap-3 select-none cursor-pointer">
                <input
                  type="checkbox"
                  checked={deleteForEveryone}
                  onChange={(e) => onChangeDeleteForEveryone(e.target.checked)}
                  className="h-4 w-4 rounded border-zinc-600 accent-sky-500 cursor-pointer"
                />
                <span
                  className={cn(
                    "text-[13.5px]",
                    isDark ? "text-zinc-200" : "text-zinc-800"
                  )}
                >
                  Также удалить для {peerDisplayName}
                </span>
              </label>

              <div className="mt-5 flex items-center justify-end gap-2">
                <button
                  type="button"
                  onClick={onCloseDeleteModal}
                  className={cn(
                    "rounded-xl px-4 py-2 text-[13.5px] font-medium transition-colors cursor-pointer",
                    isDark
                      ? "text-sky-400 hover:bg-sky-500/10"
                      : "text-sky-600 hover:bg-sky-50"
                  )}
                >
                  Отмена
                </button>
                <button
                  type="button"
                  onClick={onConfirmDelete}
                  className={cn(
                    "rounded-xl px-4 py-2 text-[13.5px] font-medium text-rose-400 transition-colors cursor-pointer",
                    isDark
                      ? "hover:bg-rose-500/15"
                      : "text-rose-600 hover:bg-rose-50"
                  )}
                >
                  Удалить
                </button>
              </div>
            </motion.div>
          </motion.div>
        )}
      </AnimatePresence>,
      document.body
    )}
  </>
);

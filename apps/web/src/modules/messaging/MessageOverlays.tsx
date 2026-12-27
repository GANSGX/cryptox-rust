import React from "react";
import { createPortal } from "react-dom";
import { AnimatePresence, motion } from "framer-motion";
import type { ClientDirectoryPeer } from "../../lib/protoWire";
import { cn } from "../../lib/utils";
import { DeleteMessageModal } from "./DeleteMessageModal";
import { ForwardModal } from "./ForwardModal";
import { MessageMenu } from "./MessageMenu";
import type { useChatMessageActions } from "./useChatMessageActions";
import type { Forwarding } from "./useForwarding";

export interface MessageOverlaysProps {
  isDark: boolean;
  activeUsername: string;
  selectedPeer: string;
  /** Чаты, куда можно переслать сообщение. */
  chats: ClientDirectoryPeer[];
  toast: string | null;
  actions: ReturnType<typeof useChatMessageActions>;
  forwarding: Forwarding;
}

/** Всё, что открывается поверх переписки: меню сообщения и окна. */
export const MessageOverlays: React.FC<MessageOverlaysProps> = ({
  isDark,
  activeUsername,
  selectedPeer,
  chats,
  toast,
  actions,
  forwarding,
}) => (
  <>
    <AnimatePresence>
      {toast && (
        <motion.div
          key="toast"
          role="status"
          initial={{ opacity: 0, y: -10, scale: 0.92 }}
          animate={{ opacity: 1, y: 0, scale: 1 }}
          exit={{ opacity: 0, y: -10, scale: 0.92 }}
          transition={{ duration: 0.16 }}
          className={cn(
            "pointer-events-none absolute top-20 left-1/2 z-30 -translate-x-1/2 rounded-full border px-4 py-1.5 text-xs font-medium shadow-xl backdrop-blur-xl",
            isDark
              ? "border-zinc-700/80 bg-[#1c1c26]/95 text-zinc-100"
              : "border-zinc-200 bg-white/95 text-zinc-800",
          )}
        >
          {toast}
        </motion.div>
      )}
    </AnimatePresence>

    <MessageMenu
      isDark={isDark}
      activeUsername={activeUsername}
      menu={actions.contextMenu}
      onClose={actions.closeContextMenu}
      onReply={(msg) => {
        forwarding.cancel();
        actions.handleStartReply(msg);
      }}
      onEdit={actions.handleStartEdit}
      onCopyText={actions.handleCopyMessageText}
      onForward={forwarding.startPicking}
      onDelete={actions.openDeleteModal}
    />

    {/* Внутри чата окна оказались бы под списком чатов */}
    {createPortal(
      <>
        <DeleteMessageModal
          isDark={isDark}
          isOpen={actions.deleteModalMessage !== null}
          hasPeer={selectedPeer !== activeUsername}
          forEveryone={actions.deleteForEveryone}
          onChangeForEveryone={actions.setDeleteForEveryone}
          onCancel={() => actions.setDeleteModalMessage(null)}
          onConfirm={() => void actions.handleConfirmDeleteMessage()}
        />
        <ForwardModal
          isDark={isDark}
          isOpen={forwarding.isPicking}
          activeUsername={activeUsername}
          chats={chats}
          onChoose={(username) => {
            actions.setReplyingToMessage(null);
            void forwarding.chooseChat(username);
          }}
          onCancel={forwarding.stopPicking}
        />
      </>,
      document.body,
    )}
  </>
);

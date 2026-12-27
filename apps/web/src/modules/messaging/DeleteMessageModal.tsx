import React from "react";
import { Check } from "lucide-react";
import { cn } from "../../lib/utils";
import { ConfirmDialog } from "../shared/ConfirmDialog";

export interface DeleteMessageModalProps {
  isDark: boolean;
  isOpen: boolean;
  /** В «Избранном» собеседника нет, спрашивать о нём незачем. */
  hasPeer: boolean;
  forEveryone: boolean;
  onChangeForEveryone: (checked: boolean) => void;
  onCancel: () => void;
  onConfirm: () => void;
}

export const DeleteMessageModal: React.FC<DeleteMessageModalProps> = ({
  isDark,
  isOpen,
  hasPeer,
  forEveryone,
  onChangeForEveryone,
  onCancel,
  onConfirm,
}) => (
  <ConfirmDialog
    isDark={isDark}
    isOpen={isOpen}
    title="Удалить сообщение?"
    confirmLabel="Удалить"
    onCancel={onCancel}
    onConfirm={onConfirm}
  >
    {hasPeer && (
      <label
        className={cn(
          "mt-4 flex items-center gap-3 text-[15px] leading-5 select-none cursor-pointer",
          isDark ? "text-zinc-300" : "text-zinc-700",
        )}
      >
        <span className="relative flex h-5 w-5 shrink-0">
          <input
            type="checkbox"
            checked={forEveryone}
            onChange={(ev) => onChangeForEveryone(ev.target.checked)}
            className={cn(
              "peer h-5 w-5 appearance-none rounded-[6px] border-2 outline-none transition-colors cursor-pointer checked:border-sky-500 checked:bg-sky-500 focus-visible:ring-2 focus-visible:ring-sky-500/50",
              isDark ? "border-zinc-600" : "border-zinc-400",
            )}
          />
          <Check className="pointer-events-none absolute inset-0 m-auto h-3.5 w-3.5 stroke-[3.5] text-white opacity-0 transition-opacity peer-checked:opacity-100" />
        </span>
        Удалить и у собеседника
      </label>
    )}
  </ConfirmDialog>
);

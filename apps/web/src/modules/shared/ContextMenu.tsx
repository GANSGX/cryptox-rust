import React, { useEffect } from "react";
import { createPortal } from "react-dom";
import { AnimatePresence, motion } from "framer-motion";
import type { LucideIcon } from "lucide-react";
import { cn } from "../../lib/utils";

const MENU_WIDTH = 208;
const ITEM_HEIGHT = 35;
const SCREEN_MARGIN = 16;

export interface MenuPosition {
  x: number;
  y: number;
}

export interface MenuItem {
  label: string;
  icon: LucideIcon;
  onSelect: () => void;
  isDanger?: boolean;
}

export interface ContextMenuProps {
  isDark: boolean;
  /** Где нажали. `null`: меню закрыто. */
  position: MenuPosition | null;
  items: MenuItem[];
  onClose: () => void;
}

/** Меню целиком помещается на экране, даже если нажали у края. */
function placeOnScreen({ x, y }: MenuPosition, itemCount: number): { left: number; top: number } {
  const fit = (value: number, size: number, screen: number) =>
    Math.max(SCREEN_MARGIN, Math.min(value, screen - size - SCREEN_MARGIN));
  return {
    left: fit(x, MENU_WIDTH, window.innerWidth),
    top: fit(y, itemCount * ITEM_HEIGHT + 10, window.innerHeight),
  };
}

function itemTone(isDark: boolean, isDanger: boolean): string {
  if (isDanger) {
    return isDark ? "text-rose-400 hover:bg-rose-500/12" : "text-rose-600 hover:bg-rose-50";
  }
  return isDark ? "hover:bg-white/[0.08]" : "hover:bg-zinc-100";
}

/** Меню по правой кнопке мыши. Закрывается нажатием в любом другом месте и по Escape. */
export const ContextMenu: React.FC<ContextMenuProps> = ({ isDark, position, items, onClose }) => {
  const isOpen = position !== null;

  useEffect(() => {
    if (!isOpen) return undefined;
    const handleKeyDown = (ev: KeyboardEvent) => {
      if (ev.key !== "Escape") return;
      // Слой под меню остаётся открытым
      ev.stopImmediatePropagation();
      onClose();
    };
    window.addEventListener("click", onClose);
    window.addEventListener("contextmenu", onClose, true);
    window.addEventListener("keydown", handleKeyDown, true);
    return () => {
      window.removeEventListener("click", onClose);
      window.removeEventListener("contextmenu", onClose, true);
      window.removeEventListener("keydown", handleKeyDown, true);
    };
  }, [isOpen, onClose]);

  // Внутри острова меню обрезалось бы его краем
  return createPortal(
    <AnimatePresence>
      {position && (
        <motion.div
          key="context-menu"
          initial={{ opacity: 0, scale: 0.92, y: 4 }}
          animate={{ opacity: 1, scale: 1, y: 0 }}
          exit={{ opacity: 0, scale: 0.94, y: 4 }}
          transition={{ type: "spring", stiffness: 460, damping: 28, mass: 0.55 }}
          style={placeOnScreen(position, items.length)}
          className={cn(
            "fixed z-50 w-[208px] overflow-hidden rounded-[14px] border p-1 shadow-2xl backdrop-blur-2xl select-none",
            isDark
              ? "border-zinc-800/85 bg-[#1c1c24]/95 text-zinc-100"
              : "border-zinc-200/90 bg-white/95 text-zinc-800",
          )}
        >
          {items.map(({ label, icon: Icon, onSelect, isDanger = false }) => (
            <button
              key={label}
              type="button"
              onClick={onSelect}
              className={cn(
                "flex w-full items-center gap-3.5 rounded-[10px] px-3 py-[7px] text-left text-[14px] font-medium transition-colors cursor-pointer",
                itemTone(isDark, isDanger),
              )}
            >
              <Icon className="h-[18px] w-[18px] shrink-0 stroke-[1.8]" />
              <span>{label}</span>
            </button>
          ))}
        </motion.div>
      )}
    </AnimatePresence>,
    document.body,
  );
};

import React, { useEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { AnimatePresence, motion } from "framer-motion";
import { FileText, Image as ImageIcon, Paperclip } from "lucide-react";
import { cn } from "../../lib/utils";

export interface AttachMenuButtonProps {
  isDark: boolean;
  disabled?: boolean;
  onFilesSelected: (files: File[], asDocument: boolean) => void;
}

interface MenuAnchor {
  left: number;
  bottom: number;
}

const MENU_SPRING = { type: "spring" as const, stiffness: 520, damping: 34, mass: 0.6 };

export const AttachMenuButton: React.FC<AttachMenuButtonProps> = ({
  isDark,
  disabled = false,
  onFilesSelected,
}) => {
  const [anchor, setAnchor] = useState<MenuAnchor | null>(null);
  const buttonRef = useRef<HTMLButtonElement | null>(null);
  const photoInputRef = useRef<HTMLInputElement | null>(null);
  const documentInputRef = useRef<HTMLInputElement | null>(null);

  const closeMenu = () => setAnchor(null);

  const toggleMenu = () => {
    if (anchor) {
      closeMenu();
      return;
    }
    const rect = buttonRef.current?.getBoundingClientRect();
    if (!rect) return;
    setAnchor({ left: rect.left, bottom: window.innerHeight - rect.top + 12 });
  };

  useEffect(() => {
    if (!anchor) return;
    const onKey = (ev: KeyboardEvent) => {
      if (ev.key !== "Escape") return;
      ev.stopImmediatePropagation();
      closeMenu();
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, [anchor]);

  const handlePicked = (
    e: React.ChangeEvent<HTMLInputElement>,
    asDocument: boolean,
  ) => {
    const files = Array.from(e.target.files ?? []);
    e.target.value = "";
    closeMenu();
    if (files.length > 0) onFilesSelected(files, asDocument);
  };

  const itemClasses = cn(
    "flex w-full items-center gap-3.5 rounded-xl px-3.5 py-2.5 text-left text-[14.5px] font-medium transition-colors cursor-pointer",
    isDark ? "text-zinc-100 hover:bg-white/[0.07]" : "text-zinc-800 hover:bg-zinc-100",
  );

  return (
    <>
      <button
        ref={buttonRef}
        type="button"
        disabled={disabled}
        onClick={toggleMenu}
        aria-label="Прикрепить файл"
        aria-haspopup="menu"
        aria-expanded={anchor !== null}
        title="Прикрепить файл"
        className={cn(
          "flex h-10 w-10 shrink-0 items-center justify-center rounded-full transition-colors cursor-pointer disabled:cursor-default disabled:opacity-40",
          anchor ? "text-sky-400" : "text-zinc-400 hover:text-zinc-200",
        )}
      >
        <Paperclip className="h-[21px] w-[21px] -rotate-45" />
      </button>

      <input
        ref={photoInputRef}
        type="file"
        accept="image/*,video/*"
        multiple
        className="hidden"
        onChange={(e) => handlePicked(e, false)}
      />
      <input
        ref={documentInputRef}
        type="file"
        multiple
        className="hidden"
        onChange={(e) => handlePicked(e, true)}
      />

      {createPortal(
        <AnimatePresence>
          {anchor && (
            <>
              <button
                type="button"
                aria-label="Закрыть меню вложений"
                onClick={closeMenu}
                className="fixed inset-0 z-[60] cursor-default bg-transparent"
              />
              <motion.div
                role="menu"
                initial={{ opacity: 0, scale: 0.88, y: 10 }}
                animate={{ opacity: 1, scale: 1, y: 0 }}
                exit={{ opacity: 0, scale: 0.9, y: 8 }}
                transition={MENU_SPRING}
                style={{ left: anchor.left, bottom: anchor.bottom, transformOrigin: "bottom left" }}
                className={cn(
                  "fixed z-[61] w-[216px] rounded-2xl border p-1.5 shadow-2xl backdrop-blur-2xl",
                  isDark
                    ? "border-zinc-800/90 bg-[#17171f]/96"
                    : "border-zinc-200/90 bg-white/97",
                )}
              >
                <button
                  type="button"
                  role="menuitem"
                  className={itemClasses}
                  onClick={() => photoInputRef.current?.click()}
                >
                  <ImageIcon className="h-5 w-5 text-sky-400" />
                  <span>Фото или видео</span>
                </button>
                <button
                  type="button"
                  role="menuitem"
                  className={itemClasses}
                  onClick={() => documentInputRef.current?.click()}
                >
                  <FileText className="h-5 w-5 text-sky-400" />
                  <span>Документ</span>
                </button>
              </motion.div>
            </>
          )}
        </AnimatePresence>,
        document.body,
      )}
    </>
  );
};

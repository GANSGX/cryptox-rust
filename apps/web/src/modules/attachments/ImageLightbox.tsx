import React, { useEffect } from "react";
import { AnimatePresence, motion } from "framer-motion";
import { Download, X } from "lucide-react";

export interface LightboxState {
  url: string;
  fileName: string;
}

export interface ImageLightboxProps {
  state: LightboxState | null;
  onClose: () => void;
}

const LightboxContent: React.FC<{ state: LightboxState; onClose: () => void }> = ({
  state,
  onClose,
}) => {
  useEffect(() => {
    const onKey = (ev: KeyboardEvent) => {
      if (ev.key !== "Escape") return;
      ev.stopImmediatePropagation();
      onClose();
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, [onClose]);

  return (
    <motion.div
      initial={{ opacity: 0 }}
      animate={{ opacity: 1 }}
      exit={{ opacity: 0 }}
      transition={{ duration: 0.18 }}
      className="fixed inset-0 z-[80] flex items-center justify-center"
    >
      <button
        type="button"
        aria-label="Закрыть просмотр"
        onClick={onClose}
        className="absolute inset-0 cursor-default bg-black/90 backdrop-blur-md"
      />

      <div className="absolute top-4 right-4 z-10 flex items-center gap-2">
        <a
          href={state.url}
          download={state.fileName}
          aria-label="Скачать"
          title="Скачать"
          className="flex h-10 w-10 items-center justify-center rounded-full bg-white/10 text-white transition-colors hover:bg-white/20 cursor-pointer"
        >
          <Download className="h-5 w-5" />
        </a>
        <button
          type="button"
          onClick={onClose}
          aria-label="Закрыть"
          title="Закрыть"
          className="flex h-10 w-10 items-center justify-center rounded-full bg-white/10 text-white transition-colors hover:bg-white/20 cursor-pointer"
        >
          <X className="h-5 w-5" />
        </button>
      </div>

      <motion.img
        src={state.url}
        alt={state.fileName}
        draggable={false}
        initial={{ opacity: 0, scale: 0.9 }}
        animate={{ opacity: 1, scale: 1 }}
        exit={{ opacity: 0, scale: 0.94 }}
        transition={{ type: "spring", stiffness: 380, damping: 32, mass: 0.75 }}
        className="pointer-events-none relative z-[1] max-h-[92vh] max-w-[94vw] select-none rounded-lg object-contain shadow-2xl"
      />
    </motion.div>
  );
};

export const ImageLightbox: React.FC<ImageLightboxProps> = ({ state, onClose }) => (
  <AnimatePresence>
    {state && <LightboxContent key={state.url} state={state} onClose={onClose} />}
  </AnimatePresence>
);

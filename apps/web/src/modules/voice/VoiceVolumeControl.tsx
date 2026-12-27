import React, { useState } from "react";
import { AnimatePresence, motion } from "framer-motion";
import { Volume1, Volume2, VolumeX } from "lucide-react";
import { cn } from "../../lib/utils";
import { PlayerSlider } from "../shared/PlayerSlider";

export interface VoiceVolumeControlProps {
  isDark: boolean;
  /** Ноль, если звук выключен. */
  volume: number;
  onToggleMute: () => void;
  onChangeVolume: (volume: number) => void;
}

function volumeIcon(volume: number): React.ReactNode {
  if (volume === 0) return <VolumeX className="h-[18px] w-[18px]" />;
  if (volume < 0.5) return <Volume1 className="h-[18px] w-[18px]" />;
  return <Volume2 className="h-[18px] w-[18px]" />;
}

/** Кнопка звука, ползунок громкости выезжает при наведении. */
export const VoiceVolumeControl: React.FC<VoiceVolumeControlProps> = ({
  isDark,
  volume,
  onToggleMute,
  onChangeVolume,
}) => {
  const [isOpen, setIsOpen] = useState(false);

  return (
    <div
      onPointerEnter={() => setIsOpen(true)}
      onPointerLeave={() => setIsOpen(false)}
      className="flex items-center"
    >
      <AnimatePresence initial={false}>
        {isOpen && (
          <motion.div
            key="volume-slider"
            initial={{ opacity: 0, width: 0, marginRight: 0 }}
            animate={{ opacity: 1, width: 88, marginRight: 4 }}
            exit={{ opacity: 0, width: 0, marginRight: 0 }}
            transition={{ type: "spring", stiffness: 460, damping: 32 }}
            className="overflow-hidden"
          >
            <PlayerSlider
              label="Громкость"
              value={volume}
              max={1}
              step={0.02}
              className="mx-2 h-8"
              onChange={onChangeVolume}
            />
          </motion.div>
        )}
      </AnimatePresence>

      <motion.button
        type="button"
        whileHover={{ scale: 1.08 }}
        whileTap={{ scale: 0.88 }}
        onClick={onToggleMute}
        aria-label={volume === 0 ? "Включить звук" : "Выключить звук"}
        className={cn(
          "flex h-8 w-8 items-center justify-center rounded-full transition-colors cursor-pointer",
          isDark ? "text-zinc-200 hover:bg-white/[0.08]" : "text-zinc-700 hover:bg-zinc-100",
        )}
      >
        {volumeIcon(volume)}
      </motion.button>
    </div>
  );
};

import React, { useState } from "react";
import { AnimatePresence, motion } from "framer-motion";
import {
  FastForward,
  Pause,
  Play,
  Rewind,
  Volume1,
  Volume2,
  VolumeX,
  X,
} from "lucide-react";
import { cn } from "../../lib/utils";
import {
  formatTopPlayerElapsed,
  formatVoiceSentTimestampLabel,
  ICON_MORPH_SPRING,
} from "./voiceFormatters";

export interface TopVoiceMediaPlayerBarProps {
  isDark: boolean;
  trackKey: string;
  senderDisplayName: string;
  sentTimestampMs: number;
  currentTimeMs: number;
  playbackProgress: number;
  isPlaying: boolean;
  playbackRate: 1 | 1.5 | 2;
  volume: number;
  isMuted: boolean;
  hasPrevVoice: boolean;
  hasNextVoice: boolean;
  onTogglePlay: () => void;
  onPrevVoice: () => void;
  onNextVoice: () => void;
  onCyclePlaybackRate: () => void;
  onToggleMute: () => void;
  onChangeVolume: (vol: number) => void;
  onJumpToMessage: () => void;
  onSeekRatio: (ratio: number) => void;
  onClosePlayer: () => void;
}

const SLOT_HEIGHT_SPRING = {
  type: "spring" as const,
  stiffness: 370,
  damping: 35,
  mass: 0.72,
};

/**
 * Верхняя плавающая капсула проигрывания ГС с плавной пружиной высоты (`height: 0 <-> 50`, `marginBottom: 0 <-> 6`):
 * благодаря анимации реальной потоковой высоты внешняя шапка чата и выпадашка поиска под ней
 * скользят вниз при старте и плавно возвращаются вверх при окончании/закрытии ГС с 0.00px телепортации!
 */
export const TopVoiceMediaPlayerBar: React.FC<TopVoiceMediaPlayerBarProps> = ({
  isDark,
  trackKey,
  senderDisplayName,
  sentTimestampMs,
  currentTimeMs,
  playbackProgress,
  isPlaying,
  playbackRate,
  volume,
  isMuted,
  hasPrevVoice,
  hasNextVoice,
  onTogglePlay,
  onPrevVoice,
  onNextVoice,
  onCyclePlaybackRate,
  onToggleMute,
  onChangeVolume,
  onJumpToMessage,
  onSeekRatio,
  onClosePlayer,
}) => {
  const [volumeHover, setVolumeHover] = useState<boolean>(false);

  const effectiveVol = isMuted ? 0 : volume;
  let speedBtnToneClass = "text-zinc-700 hover:bg-zinc-100";
  if (playbackRate !== 1) {
    speedBtnToneClass = "bg-sky-500/20 text-sky-400";
  } else if (isDark) {
    speedBtnToneClass = "text-zinc-200 hover:bg-white/[0.08]";
  }

  const renderVolumeIcon = () => {
    if (effectiveVol === 0) {
      return <VolumeX className="h-[18px] w-[18px]" />;
    }
    if (effectiveVol < 0.5) {
      return <Volume1 className="h-[18px] w-[18px]" />;
    }
    return <Volume2 className="h-[18px] w-[18px]" />;
  };

  return (
    <motion.div
      key="top-voice-player-flow-slot"
      initial={{ height: 0, marginBottom: 0, opacity: 0 }}
      animate={{ height: 50, marginBottom: 6, opacity: 1 }}
      exit={{ height: 0, marginBottom: 0, opacity: 0 }}
      transition={{
        height: SLOT_HEIGHT_SPRING,
        marginBottom: SLOT_HEIGHT_SPRING,
        opacity: { duration: 0.18, ease: "easeOut" },
      }}
      className="pointer-events-none flex w-full max-w-[740px] shrink-0 items-start justify-center overflow-visible"
    >
      <motion.div
        initial={{ y: -14, scale: 0.965, filter: "blur(5px)" }}
        animate={{ y: 0, scale: 1, filter: "blur(0px)" }}
        exit={{ y: -14, scale: 0.965, filter: "blur(5px)" }}
        transition={SLOT_HEIGHT_SPRING}
        className={cn(
          "pointer-events-auto relative flex h-[50px] w-full shrink-0 items-center justify-between gap-3 overflow-hidden rounded-full border px-3.5 shadow-xl backdrop-blur-2xl",
          isDark
            ? "border-zinc-800/90 bg-[#181820]/96 text-zinc-100"
            : "border-zinc-200/90 bg-white/96 text-zinc-900"
        )}
      >
        {/* Левая группа управления транспортом: [⏪] [⏸/▶] [⏩] */}
        <div className="flex shrink-0 items-center gap-0.5">
          <motion.button
            type="button"
            whileHover={{ scale: 1.08 }}
            whileTap={{ scale: 0.86 }}
            onClick={onPrevVoice}
            disabled={!hasPrevVoice && currentTimeMs < 1500}
            aria-label="Предыдущее голосовое"
            className={cn(
              "flex h-8 w-8 items-center justify-center rounded-full transition-colors cursor-pointer disabled:opacity-35 disabled:cursor-default",
              isDark
                ? "text-zinc-200 hover:bg-white/[0.08]"
                : "text-zinc-700 hover:bg-zinc-100"
            )}
          >
            <Rewind className="h-[17px] w-[17px] fill-current" />
          </motion.button>

          <motion.button
            type="button"
            whileHover={{ scale: 1.08 }}
            whileTap={{ scale: 0.86 }}
            onClick={onTogglePlay}
            aria-label={isPlaying ? "Пауза" : "Воспроизвести"}
            className={cn(
              "relative flex h-9 w-9 items-center justify-center rounded-full transition-colors cursor-pointer",
              isDark
                ? "text-white hover:bg-white/[0.08]"
                : "text-zinc-900 hover:bg-zinc-100"
            )}
          >
            <AnimatePresence mode="popLayout" initial={false}>
              {isPlaying ? (
                <motion.span
                  key="top-pause"
                  initial={{
                    opacity: 0,
                    scale: 0.4,
                    rotate: -18,
                    filter: "blur(3px)",
                  }}
                  animate={{
                    opacity: 1,
                    scale: 1,
                    rotate: 0,
                    filter: "blur(0px)",
                  }}
                  exit={{
                    opacity: 0,
                    scale: 0.4,
                    rotate: 18,
                    filter: "blur(3px)",
                  }}
                  transition={ICON_MORPH_SPRING}
                >
                  <Pause className="h-[19px] w-[19px] fill-current" />
                </motion.span>
              ) : (
                <motion.span
                  key="top-play"
                  initial={{
                    opacity: 0,
                    scale: 0.4,
                    rotate: 18,
                    filter: "blur(3px)",
                  }}
                  animate={{
                    opacity: 1,
                    scale: 1,
                    rotate: 0,
                    filter: "blur(0px)",
                  }}
                  exit={{
                    opacity: 0,
                    scale: 0.4,
                    rotate: -18,
                    filter: "blur(3px)",
                  }}
                  transition={ICON_MORPH_SPRING}
                >
                  <Play className="h-[19px] w-[19px] translate-x-[1px] fill-current" />
                </motion.span>
              )}
            </AnimatePresence>
          </motion.button>

          <motion.button
            type="button"
            whileHover={{ scale: 1.08 }}
            whileTap={{ scale: 0.86 }}
            onClick={onNextVoice}
            disabled={!hasNextVoice}
            aria-label="Следующее голосовое"
            className={cn(
              "flex h-8 w-8 items-center justify-center rounded-full transition-colors cursor-pointer disabled:opacity-35 disabled:cursor-default",
              isDark
                ? "text-zinc-200 hover:bg-white/[0.08]"
                : "text-zinc-700 hover:bg-zinc-100"
            )}
          >
            <FastForward className="h-[17px] w-[17px] fill-current" />
          </motion.button>
        </div>

        {/* Центральный блок с плавной сменой метаданных при автопереходе к следующему ГС */}
        <button
          type="button"
          onClick={onJumpToMessage}
          className="relative flex min-w-0 flex-1 flex-col items-start justify-center overflow-hidden text-left cursor-pointer"
        >
          <AnimatePresence mode="popLayout" initial={false}>
            <motion.div
              key={trackKey}
              initial={{ opacity: 0, y: 6 }}
              animate={{ opacity: 1, y: 0 }}
              exit={{ opacity: 0, y: -6 }}
              transition={{ duration: 0.16 }}
              className="flex w-full flex-col items-start"
            >
              <span className="max-w-full truncate text-[14px] font-semibold leading-tight">
                {senderDisplayName}
              </span>
              <span className="max-w-full truncate text-[12px] leading-tight text-zinc-400 tabular-nums">
                {formatTopPlayerElapsed(currentTimeMs)} ·{" "}
                {formatVoiceSentTimestampLabel(sentTimestampMs)}
              </span>
            </motion.div>
          </AnimatePresence>
        </button>

        {/* Правая группа управления: [🔊 + ползунок] [1X / 1.5X / 2X] [✕] */}
        <div className="flex shrink-0 items-center gap-1">
          <div
            onMouseEnter={() => setVolumeHover(true)}
            onMouseLeave={() => setVolumeHover(false)}
            className="flex items-center"
          >
            <AnimatePresence initial={false}>
              {volumeHover && (
                <motion.div
                  key="vol-slider-wrap"
                  initial={{ opacity: 0, width: 0, marginRight: 0 }}
                  animate={{ opacity: 1, width: 68, marginRight: 4 }}
                  exit={{ opacity: 0, width: 0, marginRight: 0 }}
                  transition={{ type: "spring", stiffness: 460, damping: 32 }}
                  className="flex items-center overflow-hidden"
                >
                  <input
                    type="range"
                    min={0}
                    max={1}
                    step={0.02}
                    value={effectiveVol}
                    onChange={(e) => onChangeVolume(Number(e.target.value))}
                    aria-label="Громкость"
                    className="h-1 w-full accent-sky-400 cursor-pointer"
                  />
                </motion.div>
              )}
            </AnimatePresence>

            <motion.button
              type="button"
              whileHover={{ scale: 1.08 }}
              whileTap={{ scale: 0.88 }}
              onClick={onToggleMute}
              aria-label={
                effectiveVol === 0 ? "Включить звук" : "Выключить звук"
              }
              className={cn(
                "flex h-8 w-8 items-center justify-center rounded-full transition-colors cursor-pointer",
                isDark
                  ? "text-zinc-200 hover:bg-white/[0.08]"
                  : "text-zinc-700 hover:bg-zinc-100"
              )}
            >
              {renderVolumeIcon()}
            </motion.button>
          </div>

          <motion.button
            type="button"
            whileHover={{ scale: 1.06 }}
            whileTap={{ scale: 0.88 }}
            onClick={onCyclePlaybackRate}
            aria-label="Скорость воспроизведения"
            className={cn(
              "flex h-8 min-w-[36px] items-center justify-center rounded-full px-2 text-[12.5px] font-extrabold tracking-tight tabular-nums transition-colors cursor-pointer",
              speedBtnToneClass
            )}
          >
            {playbackRate}X
          </motion.button>

          <motion.button
            type="button"
            whileHover={{ scale: 1.08 }}
            whileTap={{ scale: 0.88 }}
            onClick={onClosePlayer}
            aria-label="Закрыть плеер"
            className={cn(
              "flex h-8 w-8 items-center justify-center rounded-full transition-colors cursor-pointer",
              isDark
                ? "text-zinc-400 hover:bg-white/[0.08] hover:text-zinc-100"
                : "text-zinc-500 hover:bg-zinc-100 hover:text-zinc-900"
            )}
          >
            <X className="h-[18px] w-[18px]" />
          </motion.button>
        </div>

        <button
          type="button"
          aria-label="Перемотать голосовое сообщение"
          onClick={(e) => {
            const rect = e.currentTarget.getBoundingClientRect();
            if (rect.width > 0) {
              onSeekRatio(
                Math.max(0, Math.min(1, (e.clientX - rect.left) / rect.width))
              );
            }
          }}
          className="absolute inset-x-0 bottom-0 block h-[3px] w-full bg-white/[0.05] p-0 cursor-pointer"
        >
          <span
            style={{
              transform: `scaleX(${Math.max(0, Math.min(1, playbackProgress))})`,
              transformOrigin: "left",
            }}
            className="block h-full w-full bg-sky-400 will-change-transform"
          />
        </button>
      </motion.div>
    </motion.div>
  );
};

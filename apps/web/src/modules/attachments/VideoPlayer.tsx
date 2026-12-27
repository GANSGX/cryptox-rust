import React, { useEffect } from "react";
import { Loader2, Maximize, Minimize, Pause, Play, Volume2, VolumeX } from "lucide-react";
import { cn } from "../../lib/utils";
import { formatDuration } from "./attachmentUtils";
import { PlayerSlider } from "../shared/PlayerSlider";
import { useVideoPlayback, type VideoPlayback } from "./useVideoPlayback";

const SEEK_STEP_SEC = 5;
const VOLUME_STEP = 0.1;

export interface VideoPlayerProps {
  url: string;
  label: string;
  autoPlay?: boolean;
  /** Управление с клавиатуры без нажатия на плеер. Включать, если на экране только он. */
  hasHotkeys?: boolean;
  className?: string;
  videoClassName?: string;
}

const PlayerButton: React.FC<{
  label: string;
  onClick: () => void;
  children: React.ReactNode;
}> = ({ label, onClick, children }) => (
  <button
    type="button"
    onClick={onClick}
    aria-label={label}
    title={label}
    className="flex h-9 w-9 shrink-0 items-center justify-center rounded-full text-white transition-colors hover:bg-white/15 cursor-pointer"
  >
    {children}
  </button>
);

/** Действие по клавише. `undefined`, если клавиша плееру не нужна. */
function hotkeyAction(player: VideoPlayback, code: string): (() => void) | undefined {
  const actions: Record<string, () => void> = {
    Space: player.togglePlay,
    KeyK: player.togglePlay,
    ArrowLeft: () => player.seekBy(-SEEK_STEP_SEC),
    ArrowRight: () => player.seekBy(SEEK_STEP_SEC),
    ArrowUp: () => player.setVolume(player.volume + VOLUME_STEP),
    ArrowDown: () => player.setVolume(player.volume - VOLUME_STEP),
    KeyM: player.toggleMute,
    KeyF: player.toggleFullscreen,
  };
  return actions[code];
}

function usePlayerHotkeys(player: VideoPlayback, isEnabled: boolean): void {
  useEffect(() => {
    if (!isEnabled) return;
    const onKey = (ev: KeyboardEvent) => {
      if (ev.ctrlKey || ev.metaKey || ev.altKey) return;
      // Ползунок и кнопка в фокусе сами понимают свои клавиши
      const isOnSlider = ev.target instanceof HTMLInputElement && ev.code.startsWith("Arrow");
      const isOnButton = ev.target instanceof HTMLButtonElement && ev.code === "Space";
      const action = isOnSlider || isOnButton ? undefined : hotkeyAction(player, ev.code);
      if (!action) return;
      ev.preventDefault();
      player.showControls();
      action();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [player, isEnabled]);
}

const PlayerControls: React.FC<{ player: VideoPlayback }> = ({ player }) => (
  <div
    className={cn(
      "absolute inset-x-0 bottom-0 bg-gradient-to-t from-black/75 to-transparent px-3 pt-10 pb-2 transition-opacity duration-200 focus-within:opacity-100",
      player.areControlsShown ? "opacity-100" : "opacity-0",
    )}
  >
    <PlayerSlider
      label="Перемотка"
      value={player.currentTime}
      max={player.duration}
      step={0.1}
      loaded={player.buffered}
      className="text-white"
      valueText={formatDuration(player.currentTime * 1000)}
      onChange={player.seekTo}
    />
    <div className="flex items-center gap-1">
      <PlayerButton label={player.isPlaying ? "Пауза" : "Играть"} onClick={player.togglePlay}>
        {player.isPlaying ? (
          <Pause className="h-5 w-5 fill-current" />
        ) : (
          <Play className="h-5 w-5 fill-current" />
        )}
      </PlayerButton>
      <PlayerButton
        label={player.volume === 0 ? "Включить звук" : "Выключить звук"}
        onClick={player.toggleMute}
      >
        {player.volume === 0 ? <VolumeX className="h-5 w-5" /> : <Volume2 className="h-5 w-5" />}
      </PlayerButton>
      <PlayerSlider
        label="Громкость"
        value={player.volume}
        max={1}
        step={0.05}
        className="w-16 text-white"
        onChange={player.setVolume}
      />
      <span className="ml-2 select-none text-[12.5px] tabular-nums text-white/90">
        {formatDuration(player.currentTime * 1000)} / {formatDuration(player.duration * 1000)}
      </span>
      <span className="ml-auto" />
      <PlayerButton
        label={player.isFullscreen ? "Свернуть" : "На весь экран"}
        onClick={player.toggleFullscreen}
      >
        {player.isFullscreen ? <Minimize className="h-5 w-5" /> : <Maximize className="h-5 w-5" />}
      </PlayerButton>
    </div>
  </div>
);

/** Плеер приложения. Выглядит одинаково во всех браузерах. */
export const VideoPlayer: React.FC<VideoPlayerProps> = ({
  url,
  label,
  autoPlay = false,
  hasHotkeys = false,
  className,
  videoClassName,
}) => {
  const player = useVideoPlayback(autoPlay);
  usePlayerHotkeys(player, hasHotkeys);

  return (
    <div
      ref={player.frameRef}
      onPointerMove={player.showControls}
      className={cn(
        "relative flex items-center justify-center overflow-hidden bg-black",
        !player.areControlsShown && "cursor-none",
        className,
      )}
    >
      <video
        ref={player.videoRef}
        {...player.videoEvents}
        src={url}
        aria-label={label}
        playsInline
        className={cn("object-contain", player.isFullscreen ? "h-full w-full" : videoClassName)}
      />
      <button
        type="button"
        onClick={player.togglePlay}
        onDoubleClick={player.toggleFullscreen}
        aria-label={player.isPlaying ? "Пауза" : "Играть"}
        tabIndex={-1}
        className="absolute inset-0 flex cursor-[inherit] items-center justify-center outline-none"
      >
        {player.isWaiting && <Loader2 className="h-10 w-10 animate-spin text-white/90" />}
        {!player.isPlaying && !player.isWaiting && !player.hasError && (
          <span className="flex h-14 w-14 items-center justify-center rounded-full bg-black/55 text-white backdrop-blur-md">
            <Play className="ml-0.5 h-7 w-7 fill-current" />
          </span>
        )}
        {player.hasError && (
          <span className="px-6 text-center text-[14px] text-white/85">
            Этот браузер не может показать видео, скачайте его
          </span>
        )}
      </button>
      {!player.hasError && <PlayerControls player={player} />}
    </div>
  );
};

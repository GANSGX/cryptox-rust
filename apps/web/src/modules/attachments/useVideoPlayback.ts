import { useCallback, useEffect, useRef, useState } from "react";

const HIDE_CONTROLS_AFTER_MS = 2_500;

/** Громкость общая для всех роликов, пока открыта страница. */
let sharedVolume = 1;
let isSharedMuted = false;

/** iPhone разворачивает на весь экран только сам ролик, а не наш плеер целиком. */
interface AppleVideo extends HTMLVideoElement {
  webkitEnterFullscreen?: () => void;
}

export type VideoPlayback = ReturnType<typeof useVideoPlayback>;

/** Состояние ролика и действия плеера, без внешнего вида. */
export function useVideoPlayback(autoPlay: boolean) {
  const frameRef = useRef<HTMLDivElement | null>(null);
  const videoRef = useRef<HTMLVideoElement | null>(null);
  const hideTimerRef = useRef(0);
  const [isPlaying, setIsPlaying] = useState(false);
  const [isWaiting, setIsWaiting] = useState(false);
  const [hasError, setHasError] = useState(false);
  const [currentTime, setCurrentTime] = useState(0);
  const [duration, setDuration] = useState(0);
  const [buffered, setBuffered] = useState(0);
  const [volume, setVolumeState] = useState(isSharedMuted ? 0 : sharedVolume);
  const [isFullscreen, setIsFullscreen] = useState(false);
  const [areControlsShown, setAreControlsShown] = useState(true);

  const play = useCallback(() => {
    // Браузер вправе не запустить ролик со звуком сам: останется кнопка «играть»
    videoRef.current?.play().catch(() => undefined);
  }, []);

  const togglePlay = useCallback(() => {
    const video = videoRef.current;
    if (!video) return;
    if (video.paused) play();
    else video.pause();
  }, [play]);

  const seekTo = useCallback((seconds: number) => {
    const video = videoRef.current;
    if (!video || !Number.isFinite(video.duration)) return;
    video.currentTime = Math.min(video.duration, Math.max(0, seconds));
    setCurrentTime(video.currentTime);
  }, []);

  const seekBy = useCallback(
    (seconds: number) => seekTo((videoRef.current?.currentTime ?? 0) + seconds),
    [seekTo],
  );

  const setVolume = useCallback((next: number) => {
    const video = videoRef.current;
    const level = Math.min(1, Math.max(0, next));
    isSharedMuted = level === 0;
    if (level > 0) sharedVolume = level;
    if (video) {
      video.volume = level;
      video.muted = level === 0;
    }
    setVolumeState(level);
  }, []);

  const toggleMute = useCallback(() => {
    setVolume(isSharedMuted ? sharedVolume : 0);
  }, [setVolume]);

  const toggleFullscreen = useCallback(() => {
    const frame = frameRef.current;
    if (document.fullscreenElement) {
      void document.exitFullscreen();
    } else if (frame?.requestFullscreen) {
      frame.requestFullscreen().catch(() => undefined);
    } else {
      (videoRef.current as AppleVideo | null)?.webkitEnterFullscreen?.();
    }
  }, []);

  /** Показывает кнопки и прячет их, если мышь замерла. */
  const showControls = useCallback(() => {
    window.clearTimeout(hideTimerRef.current);
    setAreControlsShown(true);
    hideTimerRef.current = window.setTimeout(
      () => setAreControlsShown(false),
      HIDE_CONTROLS_AFTER_MS,
    );
  }, []);

  useEffect(() => {
    const video = videoRef.current;
    if (video) {
      video.volume = sharedVolume;
      video.muted = isSharedMuted;
    }
    if (autoPlay) play();
    showControls();
    const onFullscreen = () => setIsFullscreen(document.fullscreenElement === frameRef.current);
    document.addEventListener("fullscreenchange", onFullscreen);
    return () => {
      window.clearTimeout(hideTimerRef.current);
      document.removeEventListener("fullscreenchange", onFullscreen);
    };
  }, [autoPlay, play, showControls]);

  const videoEvents = {
    onPlay: () => setIsPlaying(true),
    onPause: () => setIsPlaying(false),
    onWaiting: () => setIsWaiting(true),
    onPlaying: () => setIsWaiting(false),
    onError: () => setHasError(true),
    onDurationChange: (ev: React.SyntheticEvent<HTMLVideoElement>) =>
      setDuration(Number.isFinite(ev.currentTarget.duration) ? ev.currentTarget.duration : 0),
    onTimeUpdate: (ev: React.SyntheticEvent<HTMLVideoElement>) =>
      setCurrentTime(ev.currentTarget.currentTime),
    onProgress: (ev: React.SyntheticEvent<HTMLVideoElement>) => {
      const ranges = ev.currentTarget.buffered;
      setBuffered(ranges.length > 0 ? ranges.end(ranges.length - 1) : 0);
    },
  };

  return {
    frameRef,
    videoRef,
    videoEvents,
    isPlaying,
    isWaiting,
    hasError,
    currentTime,
    duration,
    buffered,
    volume,
    isFullscreen,
    areControlsShown: areControlsShown || !isPlaying,
    togglePlay,
    seekTo,
    seekBy,
    setVolume,
    toggleMute,
    toggleFullscreen,
    showControls,
  };
}

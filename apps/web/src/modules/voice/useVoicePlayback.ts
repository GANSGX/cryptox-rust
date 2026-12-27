import { useCallback, useEffect, useRef, useState } from "react";
import type { ClientDecryptedMessageItem } from "../../lib/protoWire";
import { useVoiceFiles } from "./useVoiceFiles";

export function useVoicePlayback(
  selectedPeer: string,
  messages: ClientDecryptedMessageItem[],
  onError: (message: string) => void
) {
  const [playingVoiceMediaId, setPlayingVoiceMediaId] = useState<string>("");
  const [isVoiceAudioPlaying, setIsVoiceAudioPlaying] =
    useState<boolean>(false);
  const [voicePlaybackProgress, setVoicePlaybackProgress] = useState<number>(0);
  const [voicePlaybackTimeMs, setVoicePlaybackTimeMs] = useState<number>(0);
  const [voicePlaybackRate, setVoicePlaybackRate] = useState<1 | 1.5 | 2>(1);
  const [voiceVolume, setVoiceVolume] = useState<number>(1);
  const [isVoiceMuted, setIsVoiceMuted] = useState<boolean>(false);
  const {
    loadingVoiceMediaId,
    loadingVoiceProgress,
    rememberVoiceUrl,
    loadVoiceUrl,
  } = useVoiceFiles(onError);
  const [listenedVoiceIds, setListenedVoiceIds] = useState<
    Record<string, boolean>
  >({});

  const selectedPeerRef = useRef<string>(selectedPeer);
  const messagesRef = useRef<ClientDecryptedMessageItem[]>(messages);
  const voicePlayerAudioRef = useRef<HTMLAudioElement | null>(null);
  const voicePlaybackRafRef = useRef<number>(0);
  const voicePlaybackRateRef = useRef<1 | 1.5 | 2>(1);
  const voiceVolumeRef = useRef<number>(1);
  const isVoiceMutedRef = useRef<boolean>(false);
  /** Растет при каждом запуске и закрытии: опоздавшая загрузка не должна заиграть. */
  const playRequestRef = useRef<number>(0);
  /** Звук замолчал только на время перемотки и продолжится, когда место выберут. */
  const isHeldForSeekRef = useRef<boolean>(false);

  selectedPeerRef.current = selectedPeer;
  messagesRef.current = messages;
  voicePlaybackRateRef.current = voicePlaybackRate;
  voiceVolumeRef.current = voiceVolume;
  isVoiceMutedRef.current = isVoiceMuted;

  const stopPlaybackOnly = useCallback(() => {
    playRequestRef.current += 1;
    isHeldForSeekRef.current = false;
    if (voicePlaybackRafRef.current) {
      window.cancelAnimationFrame(voicePlaybackRafRef.current);
      voicePlaybackRafRef.current = 0;
    }
    if (voicePlayerAudioRef.current) {
      voicePlayerAudioRef.current.pause();
    }
    setIsVoiceAudioPlaying(false);
  }, []);

  const handleCloseVoicePlayer = useCallback(() => {
    playRequestRef.current += 1;
    isHeldForSeekRef.current = false;
    if (voicePlaybackRafRef.current) {
      window.cancelAnimationFrame(voicePlaybackRafRef.current);
      voicePlaybackRafRef.current = 0;
    }
    if (voicePlayerAudioRef.current) {
      voicePlayerAudioRef.current.pause();
      voicePlayerAudioRef.current = null;
    }
    setIsVoiceAudioPlaying(false);
    setVoicePlaybackProgress(0);
    setVoicePlaybackTimeMs(0);
    setPlayingVoiceMediaId("");
  }, []);

  useEffect(() => {
    handleCloseVoicePlayer();
  }, [selectedPeer, handleCloseVoicePlayer]);

  useEffect(() => {
    return () => {
      playRequestRef.current += 1;
      if (voicePlaybackRafRef.current) {
        window.cancelAnimationFrame(voicePlaybackRafRef.current);
      }
      if (voicePlayerAudioRef.current) {
        voicePlayerAudioRef.current.pause();
        voicePlayerAudioRef.current = null;
      }
    };
  }, []);

  const registerLocalVoiceBlobUrl = useCallback(
    (mediaId: string, blobUrl: string) => {
      rememberVoiceUrl(mediaId, blobUrl);
      setListenedVoiceIds((prev) => ({ ...prev, [mediaId]: true }));
    },
    [rememberVoiceUrl]
  );

  const startPlaybackProgressLoop = useCallback(
    (audio: HTMLAudioElement, fallbackDurMs: number) => {
      if (voicePlaybackRafRef.current) {
        window.cancelAnimationFrame(voicePlaybackRafRef.current);
      }
      const step = () => {
        if (voicePlayerAudioRef.current !== audio || audio.paused) {
          return;
        }
        const effectiveDurMs =
          Number.isFinite(audio.duration) && audio.duration > 0
            ? audio.duration * 1000
            : fallbackDurMs;
        const curMs = audio.currentTime * 1000;
        setVoicePlaybackTimeMs(curMs);
        setVoicePlaybackProgress(
          Math.min(1, curMs / Math.max(1, effectiveDurMs))
        );
        voicePlaybackRafRef.current = window.requestAnimationFrame(step);
      };
      voicePlaybackRafRef.current = window.requestAnimationFrame(step);
    },
    []
  );

  const startAudio = useCallback(
    async (audio: HTMLAudioElement, fallbackDurMs: number) => {
      await audio.play().catch(() => {});
      // Пока звук запускался, его могли остановить или включить другое голосовое
      if (voicePlayerAudioRef.current !== audio || audio.paused) return;
      setIsVoiceAudioPlaying(true);
      startPlaybackProgressLoop(audio, fallbackDurMs);
    },
    [startPlaybackProgressLoop]
  );

  const playVoiceMessage = useCallback(
    async (msg: ClientDecryptedMessageItem, initialRatio?: number) => {
      const mediaId = msg.voice_media_id;
      if (!mediaId) return;
      isHeldForSeekRef.current = false;

      const fallbackDurMs = Math.max(400, msg.voice_duration_ms ?? 1000);

      if (
        playingVoiceMediaId === mediaId &&
        voicePlayerAudioRef.current &&
        typeof initialRatio !== "number"
      ) {
        const currentAudio = voicePlayerAudioRef.current;
        if (!currentAudio.paused) {
          currentAudio.pause();
          if (voicePlaybackRafRef.current) {
            window.cancelAnimationFrame(voicePlaybackRafRef.current);
          }
          setIsVoiceAudioPlaying(false);
        } else {
          currentAudio.playbackRate = voicePlaybackRateRef.current;
          currentAudio.volume = isVoiceMutedRef.current
            ? 0
            : voiceVolumeRef.current;
          await startAudio(currentAudio, fallbackDurMs);
        }
        return;
      }

      if (voicePlaybackRafRef.current) {
        window.cancelAnimationFrame(voicePlaybackRafRef.current);
      }
      if (voicePlayerAudioRef.current) {
        voicePlayerAudioRef.current.pause();
        voicePlayerAudioRef.current = null;
      }

      playRequestRef.current += 1;
      const request = playRequestRef.current;
      const blobUrl = await loadVoiceUrl(selectedPeerRef.current, msg);
      if (!blobUrl || playRequestRef.current !== request) return;

      const audio = new Audio(blobUrl);
      audio.preservesPitch = true;
      audio.playbackRate = voicePlaybackRateRef.current;
      audio.volume = isVoiceMutedRef.current ? 0 : voiceVolumeRef.current;

      if (typeof initialRatio === "number") {
        audio.currentTime = (initialRatio * fallbackDurMs) / 1000;
        setVoicePlaybackProgress(initialRatio);
        setVoicePlaybackTimeMs(initialRatio * fallbackDurMs);
      } else {
        setVoicePlaybackProgress(0);
        setVoicePlaybackTimeMs(0);
      }

      audio.onended = () => {
        if (voicePlaybackRafRef.current) {
          window.cancelAnimationFrame(voicePlaybackRafRef.current);
        }
        const list = messagesRef.current;
        const currentIdx = list.findIndex(
          (item) => item.voice_media_id === mediaId
        );
        if (currentIdx >= 0) {
          for (let next = currentIdx + 1; next < list.length; next++) {
            if (list[next].voice_media_id) {
              void playVoiceMessage(list[next]);
              return;
            }
          }
        }
        setIsVoiceAudioPlaying(false);
        setVoicePlaybackProgress(0);
        setVoicePlaybackTimeMs(0);
        setPlayingVoiceMediaId("");
      };

      voicePlayerAudioRef.current = audio;
      setPlayingVoiceMediaId(mediaId);
      setListenedVoiceIds((prev) => ({ ...prev, [mediaId]: true }));
      await startAudio(audio, fallbackDurMs);
    },
    [loadVoiceUrl, playingVoiceMediaId, startAudio]
  );

  const handleSeekVoiceMessage = useCallback(
    (msg: ClientDecryptedMessageItem, ratio: number, isDragging: boolean) => {
      const mediaId = msg.voice_media_id;
      if (!mediaId) return;
      const audio = voicePlayerAudioRef.current;
      if (playingVoiceMediaId !== mediaId || !audio) {
        if (isDragging) audio?.pause();
        else void playVoiceMessage(msg, ratio);
        return;
      }

      const durSec =
        Number.isFinite(audio.duration) && audio.duration > 0
          ? audio.duration
          : Math.max(0.4, (msg.voice_duration_ms ?? 1000) / 1000);
      setVoicePlaybackProgress(ratio);
      setVoicePlaybackTimeMs(ratio * durSec * 1000);
      if (isDragging) {
        if (!audio.paused) {
          isHeldForSeekRef.current = true;
          audio.pause();
        }
        return;
      }

      const shouldPlay = isHeldForSeekRef.current || !audio.paused;
      isHeldForSeekRef.current = false;
      // Запуск раньше перемотки: с самого конца браузер начал бы запись заново
      if (shouldPlay) void startAudio(audio, durSec * 1000);
      audio.currentTime = ratio * durSec;
    },
    [playVoiceMessage, playingVoiceMediaId, startAudio]
  );

  const handleCycleVoicePlaybackRate = useCallback(() => {
    setVoicePlaybackRate((prev) => {
      let nextRate: 1 | 1.5 | 2 = 1;
      if (prev === 1) {
        nextRate = 1.5;
      } else if (prev === 1.5) {
        nextRate = 2;
      }
      if (voicePlayerAudioRef.current) {
        voicePlayerAudioRef.current.playbackRate = nextRate;
      }
      return nextRate;
    });
  }, []);

  const handleToggleVoiceMute = useCallback(() => {
    setIsVoiceMuted((prev) => {
      const nextMuted = !prev;
      if (voicePlayerAudioRef.current) {
        voicePlayerAudioRef.current.volume = nextMuted
          ? 0
          : voiceVolumeRef.current;
      }
      return nextMuted;
    });
  }, []);

  const handleChangeVoiceVolume = useCallback((vol: number) => {
    const clamped = Math.max(0, Math.min(1, vol));
    setVoiceVolume(clamped);
    setIsVoiceMuted(clamped === 0);
    if (voicePlayerAudioRef.current) {
      voicePlayerAudioRef.current.volume = clamped;
    }
  }, []);

  const activePlayingVoiceMessage = playingVoiceMediaId
    ? messages.find((m) => m.voice_media_id === playingVoiceMediaId) ?? null
    : null;
  const allChatVoiceMessages = messages.filter((m) =>
    Boolean(m.voice_media_id)
  );
  const activeVoiceListIdx = activePlayingVoiceMessage
    ? allChatVoiceMessages.findIndex(
        (m) => m.voice_media_id === activePlayingVoiceMessage.voice_media_id
      )
    : -1;
  const hasPrevVoiceTrack = activeVoiceListIdx > 0;
  const hasNextVoiceTrack =
    activeVoiceListIdx >= 0 &&
    activeVoiceListIdx < allChatVoiceMessages.length - 1;

  const handleStepVoiceTrack = useCallback(
    (dir: "prev" | "next") => {
      if (!activePlayingVoiceMessage) return;
      if (dir === "prev") {
        if (voicePlaybackTimeMs > 2200 && voicePlayerAudioRef.current) {
          voicePlayerAudioRef.current.currentTime = 0;
          setVoicePlaybackTimeMs(0);
          setVoicePlaybackProgress(0);
          return;
        }
        if (hasPrevVoiceTrack) {
          void playVoiceMessage(allChatVoiceMessages[activeVoiceListIdx - 1]);
        }
        return;
      }
      if (hasNextVoiceTrack) {
        void playVoiceMessage(allChatVoiceMessages[activeVoiceListIdx + 1]);
      }
    },
    [
      activePlayingVoiceMessage,
      activeVoiceListIdx,
      allChatVoiceMessages,
      hasNextVoiceTrack,
      hasPrevVoiceTrack,
      playVoiceMessage,
      voicePlaybackTimeMs,
    ]
  );

  return {
    playingVoiceMediaId,
    isVoiceAudioPlaying,
    voicePlaybackProgress,
    voicePlaybackTimeMs,
    voicePlaybackRate,
    voiceVolume,
    isVoiceMuted,
    loadingVoiceMediaId,
    loadingVoiceProgress,
    listenedVoiceIds,
    activePlayingVoiceMessage,
    hasPrevVoiceTrack,
    hasNextVoiceTrack,
    stopPlaybackOnly,
    handleCloseVoicePlayer,
    registerLocalVoiceBlobUrl,
    playVoiceMessage,
    handleSeekVoiceMessage,
    handleCycleVoicePlaybackRate,
    handleToggleVoiceMute,
    handleChangeVoiceVolume,
    handleStepVoiceTrack,
  };
}

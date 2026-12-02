import { useCallback, useEffect, useRef, useState } from "react";
import {
  callClientWireProtobuf,
  ClientWireOp,
  type ClientDecryptedMessageItem,
} from "../../lib/protoWire";

export function useVoicePlayback(
  activeUsername: string,
  selectedPeer: string,
  messages: ClientDecryptedMessageItem[]
) {
  const [playingVoiceMediaId, setPlayingVoiceMediaId] = useState<string>("");
  const [isVoiceAudioPlaying, setIsVoiceAudioPlaying] =
    useState<boolean>(false);
  const [voicePlaybackProgress, setVoicePlaybackProgress] = useState<number>(0);
  const [voicePlaybackTimeMs, setVoicePlaybackTimeMs] = useState<number>(0);
  const [voicePlaybackRate, setVoicePlaybackRate] = useState<1 | 1.5 | 2>(1);
  const [voiceVolume, setVoiceVolume] = useState<number>(1);
  const [isVoiceMuted, setIsVoiceMuted] = useState<boolean>(false);
  const [loadingVoiceMediaId, setLoadingVoiceMediaId] = useState<string>("");
  const [loadingVoiceProgress, setLoadingVoiceProgress] = useState<number>(0);
  const [listenedVoiceIds, setListenedVoiceIds] = useState<
    Record<string, boolean>
  >({});

  const activeUserRef = useRef<string>(activeUsername);
  const selectedPeerRef = useRef<string>(selectedPeer);
  const messagesRef = useRef<ClientDecryptedMessageItem[]>(messages);
  const voiceBlobUrlCacheRef = useRef<Map<string, string>>(new Map());
  const voicePlayerAudioRef = useRef<HTMLAudioElement | null>(null);
  const voicePlaybackRafRef = useRef<number>(0);
  const voicePlaybackRateRef = useRef<1 | 1.5 | 2>(1);
  const voiceVolumeRef = useRef<number>(1);
  const isVoiceMutedRef = useRef<boolean>(false);

  activeUserRef.current = activeUsername;
  selectedPeerRef.current = selectedPeer;
  messagesRef.current = messages;
  voicePlaybackRateRef.current = voicePlaybackRate;
  voiceVolumeRef.current = voiceVolume;
  isVoiceMutedRef.current = isVoiceMuted;

  const stopPlaybackOnly = useCallback(() => {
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
    const cache = voiceBlobUrlCacheRef.current;
    return () => {
      if (voicePlaybackRafRef.current) {
        window.cancelAnimationFrame(voicePlaybackRafRef.current);
      }
      if (voicePlayerAudioRef.current) {
        voicePlayerAudioRef.current.pause();
        voicePlayerAudioRef.current = null;
      }
      cache.forEach((u) => URL.revokeObjectURL(u));
      cache.clear();
    };
  }, []);

  const registerLocalVoiceBlobUrl = useCallback(
    (mediaId: string, blobUrl: string) => {
      voiceBlobUrlCacheRef.current.set(mediaId, blobUrl);
      setListenedVoiceIds((prev) => ({ ...prev, [mediaId]: true }));
    },
    []
  );

  const ensureVoiceBlobUrlLoaded = useCallback(
    async (msg: ClientDecryptedMessageItem): Promise<string | null> => {
      const mediaId = msg.voice_media_id;
      const peer = selectedPeerRef.current;
      if (!mediaId || !peer) return null;

      const cached = voiceBlobUrlCacheRef.current.get(mediaId);
      if (cached) return cached;

      setLoadingVoiceMediaId(mediaId);
      setLoadingVoiceProgress(0.05);

      try {
        const expectedTotal = Math.max(1, msg.voice_total_chunks ?? 1);
        const collected: Uint8Array[] = [];
        let cursorIdx = 0;
        const BATCH_CHUNKS = 8;

        while (cursorIdx < 4096) {
          const resp = await callClientWireProtobuf({
            op: ClientWireOp.FetchVoiceChunks,
            caller_username: activeUserRef.current,
            peer_username: peer,
            voice_media_id: mediaId,
            voice_chunk_index: cursorIdx,
            limit: BATCH_CHUNKS,
          });
          if (!resp.ok || resp.voice_chunks.length === 0) {
            break;
          }
          collected.push(...resp.voice_chunks);
          cursorIdx += resp.voice_chunks.length;
          setLoadingVoiceProgress(Math.min(1, cursorIdx / expectedTotal));
          if (!resp.has_more) {
            break;
          }
        }

        if (collected.length === 0) {
          return null;
        }
        const blob = new Blob(collected as BlobPart[], {
          type: msg.voice_mime_type || "audio/webm",
        });
        const objUrl = URL.createObjectURL(blob);
        voiceBlobUrlCacheRef.current.set(mediaId, objUrl);
        return objUrl;
      } finally {
        setLoadingVoiceMediaId((curr) => (curr === mediaId ? "" : curr));
        setLoadingVoiceProgress(0);
      }
    },
    []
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

  const playVoiceMessage = useCallback(
    async (msg: ClientDecryptedMessageItem, initialRatio?: number) => {
      const mediaId = msg.voice_media_id;
      if (!mediaId) return;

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
          await currentAudio.play().catch(() => {});
          setIsVoiceAudioPlaying(true);
          startPlaybackProgressLoop(currentAudio, fallbackDurMs);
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

      const blobUrl = await ensureVoiceBlobUrlLoaded(msg);
      if (!blobUrl) return;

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
      await audio.play().catch(() => {});
      setIsVoiceAudioPlaying(true);
      startPlaybackProgressLoop(audio, fallbackDurMs);
    },
    [ensureVoiceBlobUrlLoaded, playingVoiceMediaId, startPlaybackProgressLoop]
  );

  const handleSeekVoiceMessage = useCallback(
    (msg: ClientDecryptedMessageItem, ratio: number) => {
      const mediaId = msg.voice_media_id;
      if (!mediaId) return;
      const clamped = Math.max(0, Math.min(1, ratio));
      if (playingVoiceMediaId === mediaId && voicePlayerAudioRef.current) {
        const audio = voicePlayerAudioRef.current;
        const durSec =
          Number.isFinite(audio.duration) && audio.duration > 0
            ? audio.duration
            : Math.max(0.4, (msg.voice_duration_ms ?? 1000) / 1000);
        audio.currentTime = clamped * durSec;
        setVoicePlaybackProgress(clamped);
        setVoicePlaybackTimeMs(clamped * durSec * 1000);
      } else {
        void playVoiceMessage(msg, clamped);
      }
    },
    [playVoiceMessage, playingVoiceMediaId]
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

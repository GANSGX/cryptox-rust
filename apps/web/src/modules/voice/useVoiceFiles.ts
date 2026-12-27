import { useCallback, useEffect, useRef, useState } from "react";
import { errorText } from "../../lib/errors";
import type { ClientDecryptedMessageItem } from "../../lib/protoWire";
import { downloadVoice } from "./voiceDownload";

/** Скачанные голосовые: каждое загружается один раз, пока открыта страница. */
export function useVoiceFiles(onError: (message: string) => void) {
  const [loadingVoiceMediaId, setLoadingVoiceMediaId] = useState<string>("");
  const [loadingVoiceProgress, setLoadingVoiceProgress] = useState<number>(0);
  const urlsRef = useRef<Map<string, string>>(new Map());

  useEffect(() => {
    const urls = urlsRef.current;
    return () => {
      urls.forEach((url) => URL.revokeObjectURL(url));
      urls.clear();
    };
  }, []);

  const rememberVoiceUrl = useCallback((mediaId: string, url: string) => {
    urlsRef.current.set(mediaId, url);
  }, []);

  const loadVoiceUrl = useCallback(
    async (peer: string, msg: ClientDecryptedMessageItem): Promise<string | null> => {
      const mediaId = msg.voice_media_id;
      if (!mediaId || !peer) return null;

      const cached = urlsRef.current.get(mediaId);
      if (cached) return cached;

      setLoadingVoiceMediaId(mediaId);
      setLoadingVoiceProgress(0.05);

      try {
        const blob = await downloadVoice(peer, msg, setLoadingVoiceProgress);
        const url = URL.createObjectURL(blob);
        urlsRef.current.set(mediaId, url);
        return url;
      } catch (err) {
        onError(errorText(err, "Не удалось загрузить голосовое сообщение"));
        return null;
      } finally {
        setLoadingVoiceMediaId((curr) => (curr === mediaId ? "" : curr));
        setLoadingVoiceProgress(0);
      }
    },
    [onError],
  );

  return { loadingVoiceMediaId, loadingVoiceProgress, rememberVoiceUrl, loadVoiceUrl };
}

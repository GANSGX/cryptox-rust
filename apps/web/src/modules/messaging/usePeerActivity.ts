import { useCallback, useEffect, useState } from "react";

/** Сигнал повторяется, пока собеседник занят. Если повторов нет, надпись гаснет. */
const ACTIVITY_TTL_MS = 3_100;

export type PeerActivityKind = "typing" | "recording_voice";
type ActivityMap = Record<string, number>;

function dropExpired(activity: ActivityMap): ActivityMap {
  const now = Date.now();
  const alive = Object.entries(activity).filter(([, at]) => now - at < ACTIVITY_TTL_MS);
  return alive.length === Object.keys(activity).length ? activity : Object.fromEntries(alive);
}

export function usePeerActivity() {
  const [typing, setTyping] = useState<ActivityMap>({});
  const [recordingVoice, setRecordingVoice] = useState<ActivityMap>({});

  useEffect(() => {
    const timer = window.setInterval(() => {
      setTyping(dropExpired);
      setRecordingVoice(dropExpired);
    }, 1_000);
    return () => window.clearInterval(timer);
  }, []);

  const noteActivity = useCallback((kind: PeerActivityKind, peer: string) => {
    const setter = kind === "typing" ? setTyping : setRecordingVoice;
    setter((prev) => ({ ...prev, [peer]: Date.now() }));
  }, []);

  /** Сообщение пришло: собеседник больше не печатает. */
  const clearActivity = useCallback((peer: string) => {
    const without = (prev: ActivityMap) => {
      if (!(peer in prev)) return prev;
      const { [peer]: _ended, ...rest } = prev;
      return rest;
    };
    setTyping(without);
    setRecordingVoice(without);
  }, []);

  return { typing, recordingVoice, noteActivity, clearActivity };
}

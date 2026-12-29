import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { confirmLogin, endDevice, fetchLoginNotices } from "../../lib/accountApi";
import type { WireLoginNotice } from "../../lib/protoWire";
import { countUnread, noticeId, serviceChat } from "./loginNotices";
import { addSeen, readSeen } from "./seenLogins";

/** Уведомления о входах. Обновляются сами, когда в аккаунт входят или отвечают с другого устройства. */
export function useLoginNotices(isOpen: boolean) {
  const [notices, setNotices] = useState<WireLoginNotice[]>([]);
  const [placeSource, setPlaceSource] = useState("");
  const [seen, setSeen] = useState(readSeen);
  const seqRef = useRef(0);

  const refresh = useCallback(async () => {
    seqRef.current += 1;
    const seq = seqRef.current;
    // Нет связи: прежние уведомления остаются до следующего обновления
    const fresh = await fetchLoginNotices().catch(() => null);
    if (!fresh || seq !== seqRef.current) return;
    setNotices(fresh.notices);
    setPlaceSource(fresh.placeSource);
  }, []);

  useEffect(() => void refresh(), [refresh]);

  useEffect(() => {
    const note = () => {
      const isShown = isOpen && document.visibilityState === "visible";
      // О своём входе напоминать незачем, даже если потом выйти и войти снова
      const known = notices.filter((notice) => isShown || notice.is_own);
      setSeen((prev) => addSeen(prev, known.map(noticeId)));
    };
    note();
    document.addEventListener("visibilitychange", note);
    return () => document.removeEventListener("visibilitychange", note);
  }, [isOpen, notices]);

  const confirm = async (id: Uint8Array) => {
    await confirmLogin(id);
    await refresh();
  };
  const end = async (id: Uint8Array) => {
    await endDevice(id);
    await refresh();
  };

  const inList = useMemo(() => serviceChat(notices, countUnread(notices, seen)), [notices, seen]);
  return { notices, placeSource, inList, refresh, confirm, end };
}

export type LoginNotices = ReturnType<typeof useLoginNotices>;

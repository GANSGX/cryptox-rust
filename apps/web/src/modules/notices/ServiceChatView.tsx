import React, { useEffect, useRef } from "react";
import { cn } from "../../lib/utils";
import { ChatAvatar } from "../shared/ChatAvatar";
import { placeName } from "../shared/devicePlace";
import { PlaceSource } from "../shared/PlaceSource";
import { SERVICE_CHAT, SERVICE_CHAT_TITLE } from "../shared/serviceChat";
import { LoginNoticeCard } from "./LoginNoticeCard";
import { noticeId } from "./loginNotices";
import type { LoginNotices } from "./useLoginNotices";

/** Служебный чат: пишет в него только сам мессенджер. */
export const ServiceChatView: React.FC<{ isDark: boolean; login: LoginNotices }> = ({
  isDark,
  login,
}) => {
  const { notices, placeSource, confirm, end } = login;
  const feedRef = useRef<HTMLDivElement>(null);
  const hasPlace = notices.some((notice) => placeName(notice));
  const surface = isDark ? "border-zinc-800/90 bg-[#181820]" : "border-zinc-200/90 bg-white";

  // Новое внизу, как в любом чате
  useEffect(() => {
    feedRef.current?.scrollTo({ top: feedRef.current.scrollHeight });
  }, [notices.length]);

  return (
    <section aria-label={SERVICE_CHAT_TITLE} className="relative z-10 h-full">
      <header className="pointer-events-none absolute inset-x-0 top-3 z-30 px-4">
        <div
          className={cn(
            "pointer-events-auto mx-auto flex w-full max-w-[740px] items-center gap-3 rounded-full border px-3.5 py-2 shadow-xl",
            surface,
          )}
        >
          <ChatAvatar
            username={SERVICE_CHAT}
            displayName={SERVICE_CHAT_TITLE}
            isSaved={false}
            className="h-10 w-10 text-sm"
          />
          <div className="flex min-w-0 flex-col pl-0.5">
            <h2 className="truncate text-[16px] leading-tight font-semibold">
              {SERVICE_CHAT_TITLE}
            </h2>
            <span className="truncate text-[13px] text-zinc-500">служебные уведомления</span>
          </div>
        </div>
      </header>

      <div ref={feedRef} className="h-full overflow-y-auto px-4">
        <div className="mx-auto flex min-h-full w-full max-w-[740px] flex-col justify-end gap-3 pt-[84px] pb-[84px]">
          {notices.map((notice) => (
            <LoginNoticeCard
              key={noticeId(notice)}
              isDark={isDark}
              notice={notice}
              onConfirm={confirm}
              onEnd={end}
            />
          ))}
          {hasPlace && placeSource && <PlaceSource site={placeSource} />}
        </div>
      </div>

      <footer className="pointer-events-none absolute inset-x-0 bottom-3 z-20 px-4">
        <p
          className={cn(
            "mx-auto flex h-[52px] w-full max-w-[740px] items-center justify-center rounded-full border text-[14px] text-zinc-500 shadow-xl",
            surface,
          )}
        >
          Сюда нельзя писать
        </p>
      </footer>
    </section>
  );
};

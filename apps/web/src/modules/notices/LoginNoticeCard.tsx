import React from "react";
import type { WireLoginNotice } from "../../lib/protoWire";
import { cn } from "../../lib/utils";
import { placeSummary } from "../shared/devicePlace";
import { formatMoment } from "../shared/deviceTime";
import { FormError } from "../shared/FormError";
import { useSaving } from "../shared/useSaving";
import { LOGIN_TITLE, noticeHint } from "./loginNotices";

export interface LoginNoticeCardProps {
  isDark: boolean;
  notice: WireLoginNotice;
  onConfirm: (id: Uint8Array) => Promise<void>;
  onEnd: (id: Uint8Array) => Promise<void>;
}

const BUTTON =
  "h-10 flex-1 rounded-xl text-[14px] font-semibold transition-colors cursor-pointer disabled:opacity-50";

/** Сообщение о входе. Неизвестное не показывается. */
export const LoginNoticeCard: React.FC<LoginNoticeCardProps> = ({
  isDark,
  notice,
  onConfirm,
  onEnd,
}) => {
  const { isBusy, error, run } = useSaving();
  const facts = [
    ["Устройство", notice.name || "Неизвестное устройство"],
    ["Место", placeSummary(notice)],
    ["Время", formatMoment(notice.created_ms)],
  ].filter(([, value]) => value);

  return (
    <article
      aria-label={LOGIN_TITLE}
      className={cn(
        "w-full max-w-[400px] rounded-[20px] rounded-bl-md border px-4 py-3.5 shadow-sm",
        isDark
          ? "border-zinc-800/80 bg-[#181820]/95 text-zinc-100"
          : "border-zinc-200/90 bg-white/95 text-zinc-900",
      )}
    >
      <h3 className="text-[15.5px] font-semibold">{LOGIN_TITLE}</h3>
      <dl className="mt-2 space-y-1.5 text-[14px]">
        {facts.map(([label, value]) => (
          <div key={label} className="flex justify-between gap-4">
            <dt className="shrink-0 text-zinc-500">{label}</dt>
            <dd className="min-w-0 text-right break-words select-text">{value}</dd>
          </div>
        ))}
      </dl>
      <p className={cn("mt-2.5 text-[13.5px] leading-5", isDark ? "text-zinc-300" : "text-zinc-600")}>
        {noticeHint(notice)}
      </p>
      {notice.can_end && (
        <div className="mt-3 flex gap-2">
          {notice.can_confirm && (
            <button
              type="button"
              disabled={isBusy}
              onClick={() => void run(() => onConfirm(notice.id))}
              className={cn(
                BUTTON,
                isDark ? "bg-white/[0.08] hover:bg-white/[0.13]" : "bg-zinc-100 hover:bg-zinc-200",
              )}
            >
              Это я
            </button>
          )}
          <button
            type="button"
            disabled={isBusy}
            onClick={() => void run(() => onEnd(notice.id))}
            className={cn(
              BUTTON,
              isDark
                ? "bg-rose-500/15 text-rose-400 hover:bg-rose-500/25"
                : "bg-rose-50 text-rose-600 hover:bg-rose-100",
            )}
          >
            Завершить вход
          </button>
        </div>
      )}
      <div className={error ? "mt-2" : undefined}>
        <FormError isDark={isDark} text={error} />
      </div>
    </article>
  );
};

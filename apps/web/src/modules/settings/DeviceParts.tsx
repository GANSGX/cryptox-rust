import React from "react";
import { Laptop, Smartphone } from "lucide-react";
import type { WireDevice } from "../../lib/protoWire";
import { cn } from "../../lib/utils";
import { formatMoment } from "./deviceTime";
import { SettingsNote } from "./SettingsParts";

export const deviceName = (device: WireDevice) => device.name || "Неизвестное устройство";

export const DeviceIcon: React.FC<{ isDark: boolean; device: WireDevice; className: string }> = ({
  isDark,
  device,
  className,
}) => {
  const Icon = /iPhone|iPad|Android/.test(device.name) ? Smartphone : Laptop;
  return (
    <Icon className={cn("shrink-0", isDark ? "text-zinc-400" : "text-zinc-500", className)} />
  );
};

/** Почему с этого устройства пока нельзя завершить более ранние. */
export const LimitedNote: React.FC<{ isDark: boolean; untilMs: number }> = ({
  isDark,
  untilMs,
}) => (
  <SettingsNote isDark={isDark}>
    На этом устройстве вы вошли недавно. Завершить те, что вошли раньше, с него можно будет{" "}
    {formatMoment(untilMs)}.
  </SettingsNote>
);

/** Ссылка на владельца базы городов: без неё показывать место нельзя. */
export const PlaceSource: React.FC<{ site: string }> = ({ site }) => (
  <p className="px-1 text-[12px] leading-4 text-zinc-500">
    Место определено примерно, по данным{" "}
    <a
      href={`https://${site}`}
      target="_blank"
      rel="noopener noreferrer"
      className="underline underline-offset-2"
    >
      {site}
    </a>
  </p>
);

export const EndButton: React.FC<{ isDark: boolean; isBusy: boolean; label: string; onEnd: () => void }> = ({
  isDark,
  isBusy,
  label,
  onEnd,
}) => (
  <button
    type="button"
    disabled={isBusy}
    onClick={onEnd}
    className={cn(
      "w-full rounded-2xl px-3 py-2.5 text-left text-[14.5px] font-medium transition-colors cursor-pointer disabled:opacity-50",
      isDark ? "text-rose-400 hover:bg-rose-500/12" : "text-rose-600 hover:bg-rose-50",
    )}
  >
    {label}
  </button>
);

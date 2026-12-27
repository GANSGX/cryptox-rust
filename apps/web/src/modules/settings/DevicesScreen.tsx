import React from "react";
import { Laptop, Smartphone } from "lucide-react";
import type { WireDevice } from "../../lib/protoWire";
import { serverNow } from "../../lib/serverClock";
import { cn } from "../../lib/utils";
import { formatLastUsed, formatMoment } from "./deviceTime";
import { FormError, SettingsNote } from "./SettingsParts";
import type { OwnAccount } from "./useAccount";
import { useSaving } from "./useSaving";

interface DeviceRowProps {
  isDark: boolean;
  isBusy: boolean;
  device: WireDevice;
  onEnd: () => void;
}

const DeviceRow: React.FC<DeviceRowProps> = ({ isDark, isBusy, device, onEnd }) => {
  const Icon = /iPhone|iPad|Android/.test(device.name) ? Smartphone : Laptop;
  const name = device.name || "Неизвестное устройство";
  return (
    <li className="flex items-center gap-3.5 rounded-2xl px-3 py-2.5">
      <Icon className={cn("h-6 w-6 shrink-0", isDark ? "text-zinc-400" : "text-zinc-500")} />
      <div className="min-w-0 flex-1">
        <p className="truncate text-[14.5px] font-medium">{name}</p>
        <p className={cn("text-[12.5px]", device.is_current ? "text-sky-500" : "text-zinc-500")}>
          {device.is_current ? "Это устройство" : formatLastUsed(device.last_used_ms, serverNow())}
        </p>
      </div>
      {device.can_end && (
        <button
          type="button"
          disabled={isBusy}
          onClick={onEnd}
          aria-label={`Завершить ${name}`}
          className={cn(
            "shrink-0 rounded-full px-3 py-1.5 text-[13px] font-medium transition-colors cursor-pointer disabled:opacity-50",
            isDark ? "text-rose-400 hover:bg-rose-500/12" : "text-rose-600 hover:bg-rose-50",
          )}
        >
          Завершить
        </button>
      )}
    </li>
  );
};

export interface DevicesScreenProps {
  isDark: boolean;
  account: OwnAccount;
}

export const DevicesScreen: React.FC<DevicesScreenProps> = ({ isDark, account }) => {
  const { isBusy, error, run } = useSaving();
  const { devices = [], limitedUntilMs = 0 } = account.devices ?? {};
  const canEndAll = limitedUntilMs === 0 && devices.length > 1;

  return (
    <div className="px-2 pt-1">
      <ul aria-label="Устройства" className="space-y-0.5">
        {devices.map((device) => (
          <DeviceRow
            key={device.id.join()}
            isDark={isDark}
            isBusy={isBusy}
            device={device}
            onEnd={() => void run(() => account.end(device.id))}
          />
        ))}
      </ul>
      <div className="space-y-3 px-2 pt-2">
        <FormError isDark={isDark} text={error} />
        {limitedUntilMs > 0 && (
          <SettingsNote isDark={isDark}>
            На этом устройстве вы вошли недавно. Завершить те, что вошли раньше, с него можно будет{" "}
            {formatMoment(limitedUntilMs)}.
          </SettingsNote>
        )}
      </div>
      {canEndAll && (
        <button
          type="button"
          disabled={isBusy}
          onClick={() => void run(account.endOthers)}
          className={cn(
            "mt-1 w-full rounded-2xl px-3 py-2.5 text-left text-[14.5px] font-medium transition-colors cursor-pointer disabled:opacity-50",
            isDark ? "text-rose-400 hover:bg-rose-500/12" : "text-rose-600 hover:bg-rose-50",
          )}
        >
          Завершить все другие
        </button>
      )}
    </div>
  );
};

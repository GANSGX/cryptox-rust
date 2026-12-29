import React from "react";
import type { WireDevice } from "../../lib/protoWire";
import { serverNow } from "../../lib/serverClock";
import { cn } from "../../lib/utils";
import { DeviceIcon, deviceName, EndButton, LimitedNote } from "./DeviceParts";
import { networkName, placeName } from "../shared/devicePlace";
import { formatLastUsed, formatMoment } from "../shared/deviceTime";
import { FormError } from "../shared/FormError";
import type { OwnAccount } from "./useAccount";
import { PlaceSource } from "../shared/PlaceSource";
import { useSaving } from "../shared/useSaving";

export interface DeviceScreenProps {
  isDark: boolean;
  account: OwnAccount;
  device: WireDevice;
}

/** Всё, что известно об одном входе. Неизвестное не показывается. */
export const DeviceScreen: React.FC<DeviceScreenProps> = ({ isDark, account, device }) => {
  const { isBusy, error, run } = useSaving();
  const { limitedUntilMs = 0, placeSource = "" } = account.devices ?? {};
  const place = placeName(device);
  const facts = [
    ["Модель", device.model],
    ["Первый вход", formatMoment(device.created_ms)],
    ["Место", place],
    ["Сеть", networkName(device)],
    ["IP-адрес", device.address],
  ].filter(([, value]) => value);

  return (
    <div className="px-2 pb-3">
      <div className="flex flex-col items-center px-4 pt-3 pb-5 text-center">
        <DeviceIcon isDark={isDark} device={device} className="h-11 w-11" />
        <p className="mt-3 max-w-full text-[17px] leading-6 font-semibold break-words">
          {deviceName(device)}
        </p>
        <p
          className={cn(
            "mt-0.5 text-[13px]",
            device.is_current ? "text-sky-500" : "text-zinc-500",
          )}
        >
          {device.is_current ? "Это устройство" : formatLastUsed(device.last_used_ms, serverNow())}
        </p>
      </div>
      <dl className={cn("border-t", isDark ? "border-white/[0.06]" : "border-zinc-200")}>
        {facts.map(([label, value]) => (
          <div
            key={label}
            className={cn(
              "flex justify-between gap-4 border-b px-3 py-3 text-[14px]",
              isDark ? "border-white/[0.06]" : "border-zinc-200",
            )}
          >
            <dt className="shrink-0 text-zinc-500">{label}</dt>
            <dd className="min-w-0 text-right break-words select-text">{value}</dd>
          </div>
        ))}
      </dl>
      {device.can_end && (
        <div className="pt-2">
          <EndButton
            isDark={isDark}
            isBusy={isBusy}
            label="Завершить"
            onEnd={() => void run(() => account.end(device.id))}
          />
        </div>
      )}
      <div className="space-y-3 px-2 pt-3">
        <FormError isDark={isDark} text={error} />
        {!device.is_current && !device.can_end && (
          <LimitedNote isDark={isDark} untilMs={limitedUntilMs} />
        )}
        {place && placeSource && <PlaceSource site={placeSource} />}
      </div>
    </div>
  );
};

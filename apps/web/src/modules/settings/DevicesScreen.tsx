import React from "react";
import { ChevronRight } from "lucide-react";
import type { WireDevice } from "../../lib/protoWire";
import { serverNow } from "../../lib/serverClock";
import { cn } from "../../lib/utils";
import { DeviceIcon, deviceName, EndButton, LimitedNote } from "./DeviceParts";
import { placeName, placeSummary } from "../shared/devicePlace";
import { formatLastUsed } from "../shared/deviceTime";
import { FormError } from "../shared/FormError";
import type { OwnAccount } from "./useAccount";
import { PlaceSource } from "../shared/PlaceSource";
import { useSaving } from "../shared/useSaving";

interface DeviceListProps {
  isDark: boolean;
  label: string;
  devices: WireDevice[];
  onOpen: (device: WireDevice) => void;
}

const DeviceList: React.FC<DeviceListProps> = ({ isDark, label, devices, onOpen }) => (
  <>
    <h3 className="px-3 pt-2 pb-1 text-[12.5px] font-medium text-zinc-500">{label}</h3>
    <ul aria-label={label} className="space-y-0.5">
      {devices.map((device) => {
        const place = placeSummary(device);
        return (
          <li key={device.id.join()}>
            <button
              type="button"
              onClick={() => onOpen(device)}
              className={cn(
                "flex w-full items-center gap-3.5 rounded-2xl px-3 py-2.5 text-left transition-colors cursor-pointer",
                isDark ? "hover:bg-zinc-800/45" : "hover:bg-zinc-100",
              )}
            >
              <DeviceIcon isDark={isDark} device={device} className="h-6 w-6" />
              <span className="min-w-0 flex-1">
                <span className="block truncate text-[14.5px] font-medium">
                  {deviceName(device)}
                </span>
                {place && (
                  <span className="block truncate text-[12.5px] text-zinc-500">{place}</span>
                )}
                <span
                  className={cn(
                    "block text-[12.5px]",
                    device.is_current ? "text-sky-500" : "text-zinc-500",
                  )}
                >
                  {formatLastUsed(device.last_used_ms, serverNow())}
                </span>
              </span>
              <ChevronRight className="h-4 w-4 shrink-0 text-zinc-500" />
            </button>
          </li>
        );
      })}
    </ul>
  </>
);

export interface DevicesScreenProps {
  isDark: boolean;
  account: OwnAccount;
  onOpen: (device: WireDevice) => void;
}

export const DevicesScreen: React.FC<DevicesScreenProps> = ({ isDark, account, onOpen }) => {
  const { isBusy, error, run } = useSaving();
  const { devices = [], limitedUntilMs = 0, placeSource = "" } = account.devices ?? {};
  const current = devices.filter((device) => device.is_current);
  const others = devices.filter((device) => !device.is_current);
  const hasPlaces = devices.some((device) => placeName(device));

  return (
    <div className="px-2 pb-3">
      <DeviceList isDark={isDark} label="Это устройство" devices={current} onOpen={onOpen} />
      {others.length > 0 && (
        <DeviceList isDark={isDark} label="Другие устройства" devices={others} onOpen={onOpen} />
      )}
      {limitedUntilMs === 0 && others.length > 0 && (
        <EndButton
          isDark={isDark}
          isBusy={isBusy}
          label="Завершить все другие"
          onEnd={() => void run(account.endOthers)}
        />
      )}
      <div className="space-y-3 px-2 pt-2">
        <FormError isDark={isDark} text={error} />
        {limitedUntilMs > 0 && <LimitedNote isDark={isDark} untilMs={limitedUntilMs} />}
        {hasPlaces && placeSource && <PlaceSource site={placeSource} />}
      </div>
    </div>
  );
};

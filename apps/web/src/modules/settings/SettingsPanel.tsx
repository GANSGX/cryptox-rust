import React from "react";
import { AnimatePresence, motion } from "framer-motion";
import { ChevronRight, LogOut, MonitorSmartphone, KeyRound, UserRound } from "lucide-react";
import type { LucideIcon } from "lucide-react";
import { signOut } from "../../lib/authApi";
import { cn } from "../../lib/utils";
import { ChatAvatar } from "../shared/ChatAvatar";
import { ConfirmDialog } from "../shared/ConfirmDialog";
import { DeviceScreen } from "./DeviceScreen";
import { DevicesScreen } from "./DevicesScreen";
import { PasswordScreen } from "./PasswordScreen";
import { ProfileScreen } from "./ProfileScreen";
import { ScreenHeader } from "./SettingsParts";
import { FormError } from "../shared/FormError";
import type { Settings, SettingsScreen } from "./useSettings";
import { useSaving } from "../shared/useSaving";

const TITLES: Record<SettingsScreen, string> = {
  main: "Настройки",
  profile: "Профиль",
  password: "Пароль",
  devices: "Устройства",
  device: "Устройство",
};

interface SettingsRowProps {
  isDark: boolean;
  icon: LucideIcon;
  label: string;
  value?: string;
  onSelect: () => void;
}

const SettingsRow: React.FC<SettingsRowProps> = ({ isDark, icon: Icon, label, value, onSelect }) => (
  <button
    type="button"
    onClick={onSelect}
    className={cn(
      "flex w-full items-center gap-4 rounded-2xl px-3.5 py-3 text-left text-[15px] font-medium transition-colors cursor-pointer",
      isDark ? "hover:bg-zinc-800/45" : "hover:bg-zinc-100",
    )}
  >
    <Icon className={cn("h-5 w-5 shrink-0", isDark ? "text-zinc-400" : "text-zinc-500")} />
    <span className="flex-1">{label}</span>
    {value && <span className="text-[13.5px] text-zinc-500">{value}</span>}
    <ChevronRight className="h-4 w-4 shrink-0 text-zinc-500" />
  </button>
);

const MainScreen: React.FC<{ isDark: boolean; settings: Settings }> = ({ isDark, settings }) => {
  const { account, open, setIsLeaving } = settings;
  const { username, name, devices } = account;
  return (
    <div className="flex min-h-full flex-col px-3 pb-3">
      <div className="flex flex-col items-center px-4 pt-2 pb-5 text-center">
        <ChatAvatar
          username={username}
          displayName={name}
          isSaved={false}
          className="h-24 w-24 text-[30px]"
        />
        <p className="mt-3 max-w-full text-[19px] leading-6 font-semibold break-words">{name}</p>
        <p className="mt-0.5 text-[13.5px] text-zinc-500 select-text">@{username}</p>
      </div>
      <SettingsRow
        isDark={isDark}
        icon={UserRound}
        label="Профиль"
        onSelect={() => open("profile")}
      />
      <SettingsRow
        isDark={isDark}
        icon={KeyRound}
        label="Пароль"
        onSelect={() => open("password")}
      />
      <SettingsRow
        isDark={isDark}
        icon={MonitorSmartphone}
        label="Устройства"
        value={devices ? String(devices.devices.length) : undefined}
        onSelect={() => open("devices")}
      />
      <button
        type="button"
        onClick={() => setIsLeaving(true)}
        className={cn(
          "mt-auto flex w-full items-center gap-4 rounded-2xl px-3.5 py-3 text-left text-[15px] font-medium transition-colors cursor-pointer",
          isDark ? "text-rose-400 hover:bg-rose-500/12" : "text-rose-600 hover:bg-rose-50",
        )}
      >
        <LogOut className="h-5 w-5 shrink-0" />
        Выйти
      </button>
    </div>
  );
};

export interface SettingsPanelProps {
  isDark: boolean;
  settings: Settings;
  /** Ключи стёрты, пора показать экран входа. */
  onSignedOut: () => void;
}

/** Настройки поверх списка чатов. Открытый чат справа остаётся на месте. */
export const SettingsPanel: React.FC<SettingsPanelProps> = ({ isDark, settings, onSignedOut }) => {
  const { account, screen, device, isLeaving, setIsLeaving, openDevice, back } = settings;
  const { isBusy, error, run } = useSaving();

  const handleSignOut = async () => {
    if (await run(signOut)) onSignedOut();
  };

  return (
    <>
      <AnimatePresence initial={false}>
        {screen && (
          <motion.section
            key={screen}
            aria-label={TITLES[screen]}
            initial={{ opacity: 0, x: 24 }}
            animate={{ opacity: 1, x: 0 }}
            exit={{ opacity: 0, x: 24 }}
            transition={{ duration: 0.16 }}
            className={cn(
              "absolute inset-0 z-10 flex flex-col",
              isDark ? "bg-[#15151b] text-zinc-100" : "bg-white text-zinc-900",
            )}
          >
            <ScreenHeader isDark={isDark} title={TITLES[screen]} onBack={back} />
            <div className="min-h-0 flex-1 overflow-y-auto">
              {screen === "main" && <MainScreen isDark={isDark} settings={settings} />}
              {screen === "profile" && (
                <ProfileScreen isDark={isDark} account={account} onDone={back} />
              )}
              {screen === "password" && <PasswordScreen isDark={isDark} account={account} />}
              {screen === "devices" && (
                <DevicesScreen isDark={isDark} account={account} onOpen={openDevice} />
              )}
              {screen === "device" && device && (
                <DeviceScreen isDark={isDark} account={account} device={device} />
              )}
            </div>
          </motion.section>
        )}
      </AnimatePresence>
      <ConfirmDialog
        isDark={isDark}
        isOpen={isLeaving}
        title="Выйти из аккаунта?"
        confirmLabel="Выйти"
        isBusy={isBusy}
        onCancel={() => setIsLeaving(false)}
        onConfirm={() => void handleSignOut()}
      >
        <p className={cn("mt-2 text-[14px] leading-5", isDark ? "text-zinc-400" : "text-zinc-600")}>
          Чтобы вернуться, понадобится пароль или ключ восстановления. Переписка сохранится.
        </p>
        <div className="pt-2 empty:hidden">
          <FormError isDark={isDark} text={error} />
        </div>
      </ConfirmDialog>
    </>
  );
};

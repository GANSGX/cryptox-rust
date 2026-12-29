import React, { useState } from "react";
import type { OwnAccount } from "./useAccount";
import { SettingsField, SubmitButton } from "./SettingsParts";
import { FormError } from "../shared/FormError";
import { useSaving } from "../shared/useSaving";

const MAX_NAME_LENGTH = 64;

export interface ProfileScreenProps {
  isDark: boolean;
  account: OwnAccount;
  onDone: () => void;
}

export const ProfileScreen: React.FC<ProfileScreenProps> = ({ isDark, account, onDone }) => {
  const [name, setName] = useState(account.name);
  const { isBusy, error, run } = useSaving();
  const clean = name.trim();

  const handleSubmit = async (ev: React.FormEvent) => {
    ev.preventDefault();
    if (await run(() => account.rename(clean))) onDone();
  };

  return (
    <form onSubmit={(ev) => void handleSubmit(ev)} className="space-y-4 px-4 pt-2">
      <SettingsField
        isDark={isDark}
        label="Имя"
        value={name}
        onChange={setName}
        autoComplete="name"
        maxLength={MAX_NAME_LENGTH}
      />
      <FormError isDark={isDark} text={error} />
      <SubmitButton
        label="Сохранить"
        isBusy={isBusy}
        isDisabled={clean === "" || clean === account.name}
      />
    </form>
  );
};

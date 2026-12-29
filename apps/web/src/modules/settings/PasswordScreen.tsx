import React, { useMemo, useState } from "react";
import { changePassword } from "../../lib/accountApi";
import { evaluatePasswordStrength } from "../shared/passwordPolicy";
import { PasswordStrengthHint } from "../shared/PasswordStrengthHint";
import { formatMoment } from "../shared/deviceTime";
import type { OwnAccount } from "./useAccount";
import { SettingsField, SettingsNote, SubmitButton } from "./SettingsParts";
import { FormError } from "../shared/FormError";
import { useSaving } from "../shared/useSaving";

export interface PasswordScreenProps {
  isDark: boolean;
  account: OwnAccount;
}

export const PasswordScreen: React.FC<PasswordScreenProps> = ({ isDark, account }) => {
  const [oldPassword, setOldPassword] = useState("");
  const [newPassword, setNewPassword] = useState("");
  const [isChanged, setIsChanged] = useState(false);
  const { isBusy, error, setError, run } = useSaving();
  const { username, name } = account;
  const limitedUntilMs = account.devices?.limitedUntilMs ?? 0;
  const evaluation = useMemo(
    () => evaluatePasswordStrength(newPassword, [username, name]),
    [newPassword, username, name],
  );

  const handleSubmit = async (ev: React.FormEvent) => {
    ev.preventDefault();
    if (oldPassword === newPassword) {
      setError("Новый пароль совпадает со старым");
      return;
    }
    setIsChanged(await run(() => changePassword(oldPassword, newPassword)));
  };

  if (isChanged) {
    return (
      <div className="px-4 pt-2">
        <SettingsNote isDark={isDark}>
          Пароль изменён. На других устройствах нужно войти заново.
        </SettingsNote>
      </div>
    );
  }
  if (limitedUntilMs > 0) {
    return (
      <div className="px-4 pt-2">
        <SettingsNote isDark={isDark}>
          На этом устройстве вы вошли недавно. Сменить пароль с него можно будет{" "}
          {formatMoment(limitedUntilMs)}, а с тех, где вы вошли раньше, уже сейчас.
        </SettingsNote>
      </div>
    );
  }
  return (
    <form onSubmit={(ev) => void handleSubmit(ev)} className="space-y-4 px-4 pt-2">
      {/* По нему браузер понимает, для какого аккаунта запомнить пароль */}
      <input type="text" autoComplete="username" value={username} readOnly hidden />
      <SettingsField
        isDark={isDark}
        label="Старый пароль"
        value={oldPassword}
        onChange={setOldPassword}
        autoComplete="current-password"
        isPassword
      />
      <div>
        <SettingsField
          isDark={isDark}
          label="Новый пароль"
          value={newPassword}
          onChange={setNewPassword}
          autoComplete="new-password"
          isPassword
        />
        <PasswordStrengthHint
          isDark={isDark}
          isVisible={newPassword !== ""}
          evaluation={evaluation}
        />
      </div>
      <FormError isDark={isDark} text={error} />
      <SubmitButton
        label="Сменить пароль"
        isBusy={isBusy}
        isDisabled={oldPassword === "" || !evaluation.isPasswordFullyValid}
      />
    </form>
  );
};

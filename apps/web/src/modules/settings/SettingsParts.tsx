import React, { useId, useState } from "react";
import { ArrowLeft, Eye, EyeOff, Loader2 } from "lucide-react";
import { cn } from "../../lib/utils";

export const ScreenHeader: React.FC<{ isDark: boolean; title: string; onBack: () => void }> = ({
  isDark,
  title,
  onBack,
}) => (
  <div className="flex shrink-0 items-center gap-2 px-3 pt-3 pb-2.5">
    <button
      type="button"
      onClick={onBack}
      aria-label="Назад"
      className={cn(
        "flex h-10 w-10 items-center justify-center rounded-full transition-colors cursor-pointer",
        isDark ? "text-zinc-300 hover:bg-zinc-800/70" : "text-zinc-600 hover:bg-zinc-100",
      )}
    >
      <ArrowLeft className="h-5 w-5" />
    </button>
    <h2 className="text-[17px] font-semibold">{title}</h2>
  </div>
);

export interface SettingsFieldProps {
  isDark: boolean;
  label: string;
  value: string;
  onChange: (value: string) => void;
  autoComplete: string;
  isPassword?: boolean;
  maxLength?: number;
}

export const SettingsField: React.FC<SettingsFieldProps> = ({
  isDark,
  label,
  value,
  onChange,
  autoComplete,
  isPassword = false,
  maxLength,
}) => {
  const id = useId();
  const [isShown, setIsShown] = useState(false);
  const Icon = isShown ? EyeOff : Eye;
  return (
    <div className="space-y-1.5">
      <label
        htmlFor={id}
        className={cn("block text-xs font-medium", isDark ? "text-zinc-400" : "text-zinc-600")}
      >
        {label}
      </label>
      <div className="relative">
        <input
          id={id}
          type={isPassword && !isShown ? "password" : "text"}
          autoComplete={autoComplete}
          value={value}
          maxLength={maxLength}
          onChange={(ev) => onChange(ev.target.value)}
          className={cn(
            "h-11 w-full rounded-xl border px-3.5 text-[14.5px] outline-none transition-colors",
            isPassword && "pr-11",
            isDark
              ? "border-zinc-800 bg-[#202028] text-zinc-100 focus:border-zinc-600"
              : "border-zinc-200 bg-zinc-50 text-zinc-900 focus:border-zinc-400 focus:bg-white",
          )}
        />
        {isPassword && (
          <button
            type="button"
            onClick={() => setIsShown((shown) => !shown)}
            aria-label={isShown ? "Скрыть пароль" : "Показать пароль"}
            className="absolute top-1/2 right-3.5 -translate-y-1/2 text-zinc-500 hover:text-zinc-400 cursor-pointer"
          >
            <Icon className="h-4 w-4" />
          </button>
        )}
      </div>
    </div>
  );
};

export const SubmitButton: React.FC<{ label: string; isBusy: boolean; isDisabled: boolean }> = ({
  label,
  isBusy,
  isDisabled,
}) => (
  <button
    type="submit"
    disabled={isBusy || isDisabled}
    className="flex h-11 w-full items-center justify-center rounded-xl bg-sky-500 text-[14.5px] font-semibold text-white transition-colors hover:bg-sky-400 cursor-pointer disabled:cursor-default disabled:opacity-45 disabled:hover:bg-sky-500"
  >
    {isBusy ? <Loader2 aria-label="Сохраняем" className="h-4 w-4 animate-spin" /> : label}
  </button>
);

/** Ошибка под формой. */
export const FormError: React.FC<{ isDark: boolean; text: string }> = ({ isDark, text }) =>
  text ? (
    <p role="alert" className={cn("text-[13px]", isDark ? "text-rose-400" : "text-rose-600")}>
      {text}
    </p>
  ) : null;

/** Спокойное пояснение: ничего не сломалось. */
export const SettingsNote: React.FC<{ isDark: boolean; children: React.ReactNode }> = ({
  isDark,
  children,
}) => (
  <p
    role="status"
    className={cn(
      "rounded-xl px-3.5 py-3 text-[13px] leading-5",
      isDark ? "bg-white/[0.05] text-zinc-300" : "bg-zinc-100 text-zinc-600",
    )}
  >
    {children}
  </p>
);

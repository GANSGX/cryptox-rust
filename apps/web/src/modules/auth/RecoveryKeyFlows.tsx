import React, { useState } from "react";
import { motion } from "framer-motion";
import {
  ArrowLeft,
  ArrowRight,
  AtSign,
  Check,
  Copy,
  Eye,
  EyeOff,
  KeyRound,
  Loader2,
  Lock,
} from "lucide-react";
import { cn } from "../../lib/utils";

export interface RecoveryKeyIssuedCardProps {
  isDark: boolean;
  registeredUsername: string;
  issuedRecoveryKey: string;
  onContinueToMessenger: () => void;
}

export const RecoveryKeyIssuedCard: React.FC<RecoveryKeyIssuedCardProps> = ({
  isDark,
  registeredUsername,
  issuedRecoveryKey,
  onContinueToMessenger,
}) => {
  const [copiedKey, setCopiedKey] = useState(false);

  const handleCopyRecoveryKey = async () => {
    if (!issuedRecoveryKey) return;
    try {
      await navigator.clipboard.writeText(issuedRecoveryKey);
      setCopiedKey(true);
      window.setTimeout(() => setCopiedKey(false), 2000);
    } catch {
      setCopiedKey(false);
    }
  };

  return (
    <motion.div
      key="view-recovery-issued"
      initial={{ opacity: 0, scale: 0.97 }}
      animate={{ opacity: 1, scale: 1 }}
      exit={{ opacity: 0, scale: 0.97 }}
      transition={{ duration: 0.2 }}
      className="space-y-4"
    >
      <div
        className={cn(
          "rounded-2xl border p-4",
          isDark ? "border-zinc-800 bg-zinc-900/80" : "border-zinc-200 bg-zinc-50",
        )}
      >
        <div className="mb-1.5 flex items-center justify-between">
          <span className="text-[11px] font-semibold uppercase tracking-wider text-zinc-500">
            Резервный ключ восстановления
          </span>
          <span className="font-mono text-[11px] text-emerald-500">
            @{registeredUsername}
          </span>
        </div>
        <div className="flex items-center justify-between gap-2">
          <code
            className={cn(
              "font-mono text-sm font-semibold tracking-wider select-all",
              isDark ? "text-zinc-100" : "text-zinc-900",
            )}
          >
            {issuedRecoveryKey}
          </code>
          <button
            type="button"
            onClick={handleCopyRecoveryKey}
            className={cn(
              "flex h-8 w-8 shrink-0 items-center justify-center rounded-lg border transition-colors cursor-pointer",
              isDark
                ? "border-zinc-700 bg-zinc-800 text-zinc-200 hover:bg-zinc-700"
                : "border-zinc-300 bg-white text-zinc-700 hover:bg-zinc-100",
            )}
            title="Скопировать ключ"
          >
            {copiedKey ? (
              <Check className="h-4 w-4 text-emerald-500" />
            ) : (
              <Copy className="h-4 w-4" />
            )}
          </button>
        </div>
        <p className="mt-2 text-[11px] leading-relaxed text-zinc-500">
          Сохраните этот ключ. С ним можно задать новый пароль и вернуть переписку.
          Мы его не храним: если потерять и пароль, и ключ, доступ не восстановит никто.
        </p>
      </div>

      <button
        type="button"
        onClick={onContinueToMessenger}
        className={cn(
          "flex h-11 w-full items-center justify-center gap-2 rounded-xl text-sm font-semibold transition-all cursor-pointer",
          isDark
            ? "bg-white text-zinc-950 hover:bg-zinc-200"
            : "bg-zinc-900 text-white hover:bg-zinc-800",
        )}
      >
        <span>Перейти в мессенджер</span>
        <ArrowRight className="h-4 w-4" />
      </button>
    </motion.div>
  );
};

export interface RecoverPasswordFormProps {
  isDark: boolean;
  loading: boolean;
  recId: string;
  recKey: string;
  recNewPassword: string;
  onChangeRecId: (value: string) => void;
  onChangeRecKey: (value: string) => void;
  onChangeRecNewPassword: (value: string) => void;
  onBackToLogin: () => void;
  onSubmit: (e: React.FormEvent) => void;
}

export const RecoverPasswordForm: React.FC<RecoverPasswordFormProps> = ({
  isDark,
  loading,
  recId,
  recKey,
  recNewPassword,
  onChangeRecId,
  onChangeRecKey,
  onChangeRecNewPassword,
  onBackToLogin,
  onSubmit,
}) => {
  const [showPass, setShowPass] = useState(false);
  const inputClasses = isDark
    ? "border-zinc-800 bg-zinc-900/80 text-zinc-100 placeholder:text-zinc-600 focus:border-zinc-600"
    : "border-zinc-200 bg-zinc-50 text-zinc-900 placeholder:text-zinc-400 focus:border-zinc-400 focus:bg-white";

  return (
    <motion.form
      key="form-recover"
      initial={{ opacity: 0, x: 14 }}
      animate={{ opacity: 1, x: 0 }}
      exit={{ opacity: 0, x: -14 }}
      transition={{ type: "spring", stiffness: 380, damping: 32 }}
      onSubmit={onSubmit}
      className="space-y-3.5"
    >
      <div className="space-y-1">
        <label
          htmlFor="rec-id"
          className={cn(
            "block text-xs font-medium",
            isDark ? "text-zinc-300" : "text-zinc-700",
          )}
        >
          Логин или почта
        </label>
        <div className="relative">
          <AtSign className="pointer-events-none absolute top-1/2 left-3.5 h-4 w-4 -translate-y-1/2 text-zinc-500" />
          <input
            id="rec-id"
            type="text"
            value={recId}
            onChange={(e) => onChangeRecId(e.target.value)}
            placeholder="username / mail"
            className={cn(
              "h-10 w-full rounded-xl border pr-3.5 pl-10 text-sm outline-none transition-colors",
              inputClasses,
            )}
          />
        </div>
      </div>

      <div className="space-y-1">
        <label
          htmlFor="rec-key"
          className={cn(
            "block text-xs font-medium",
            isDark ? "text-zinc-300" : "text-zinc-700",
          )}
        >
          Резервный ключ (Recovery Key)
        </label>
        <div className="relative">
          <KeyRound className="pointer-events-none absolute top-1/2 left-3.5 h-4 w-4 -translate-y-1/2 text-zinc-500" />
          <input
            id="rec-key"
            type="text"
            value={recKey}
            onChange={(e) => onChangeRecKey(e.target.value.toUpperCase())}
            placeholder="CX-XXXX-XXXX-XXXX-XXXX"
            className={cn(
              "h-10 w-full rounded-xl border pr-3.5 pl-10 font-mono text-xs tracking-wider outline-none transition-colors",
              inputClasses,
            )}
          />
        </div>
      </div>

      <div className="space-y-1">
        <label
          htmlFor="rec-new-pass"
          className={cn(
            "block text-xs font-medium",
            isDark ? "text-zinc-300" : "text-zinc-700",
          )}
        >
          Новый пароль
        </label>
        <div className="relative">
          <Lock className="pointer-events-none absolute top-1/2 left-3.5 h-4 w-4 -translate-y-1/2 text-zinc-500" />
          <input
            id="rec-new-pass"
            type={showPass ? "text" : "password"}
            value={recNewPassword}
            onChange={(e) => onChangeRecNewPassword(e.target.value)}
            placeholder="password"
            className={cn(
              "h-10 w-full rounded-xl border pr-10 pl-10 text-sm outline-none transition-colors",
              inputClasses,
            )}
          />
          <button
            type="button"
            onClick={() => setShowPass((v) => !v)}
            aria-label="Показать или скрыть пароль"
            className="absolute top-1/2 right-3 -translate-y-1/2 text-zinc-500 hover:text-zinc-300 cursor-pointer"
          >
            {showPass ? (
              <EyeOff className="h-4 w-4" />
            ) : (
              <Eye className="h-4 w-4" />
            )}
          </button>
        </div>
      </div>

      <button
        type="submit"
        disabled={loading}
        className={cn(
          "mt-1 flex h-11 w-full items-center justify-center gap-2 rounded-xl text-sm font-semibold transition-all cursor-pointer disabled:opacity-50",
          isDark
            ? "bg-white text-zinc-950 hover:bg-zinc-200"
            : "bg-zinc-900 text-white hover:bg-zinc-800",
        )}
      >
        {loading ? (
          <Loader2 className="h-4 w-4 animate-spin" />
        ) : (
          <span>Обновить пароль</span>
        )}
      </button>

      <button
        type="button"
        onClick={onBackToLogin}
        className={cn(
          "flex h-9 w-full items-center justify-center gap-1.5 rounded-xl text-xs font-medium transition-colors cursor-pointer",
          isDark
            ? "text-zinc-400 hover:text-zinc-200"
            : "text-zinc-500 hover:text-zinc-900",
        )}
      >
        <ArrowLeft className="h-3.5 w-3.5" />
        <span>Назад ко входу</span>
      </button>
    </motion.form>
  );
};

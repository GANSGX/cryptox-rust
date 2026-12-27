import React, { useState } from "react";
import { AnimatePresence, motion } from "framer-motion";
import {
  ArrowRight,
  AtSign,
  Check,
  Eye,
  EyeOff,
  Loader2,
  Lock,
  Mail,
  User,
  XCircle,
} from "lucide-react";
import { cn } from "../../lib/utils";
import type { PasswordEvaluation } from "../shared/passwordPolicy";
import { PasswordStrengthHint } from "../shared/PasswordStrengthHint";
import type { UsernameStatus } from "./useAuthForms";

function getUsernameInputBorderClasses(
  status: UsernameStatus,
  isDark: boolean,
): string {
  if (status === "available") {
    return isDark
      ? "border-emerald-500/50 bg-zinc-900/80 text-zinc-100"
      : "border-emerald-500/60 bg-white text-zinc-900";
  }
  if (status === "taken" || status === "invalid") {
    return isDark
      ? "border-rose-500/50 bg-zinc-900/80 text-zinc-100"
      : "border-rose-400 bg-white text-zinc-900";
  }
  return isDark
    ? "border-zinc-800 bg-zinc-900/80 text-zinc-100 placeholder:text-zinc-600 focus:border-zinc-600"
    : "border-zinc-200 bg-zinc-50 text-zinc-900 placeholder:text-zinc-400 focus:border-zinc-400 focus:bg-white";
}

export interface RegisterFormProps {
  isDark: boolean;
  loading: boolean;
  regName: string;
  regEmail: string;
  regUsername: string;
  regPassword: string;
  usernameStatus: UsernameStatus;
  usernameHint: string;
  passwordEval: PasswordEvaluation;
  onChangeName: (value: string) => void;
  onChangeEmail: (value: string) => void;
  onChangeUsername: (value: string) => void;
  onChangePassword: (value: string) => void;
  onSubmit: (e: React.FormEvent) => void;
}

export const RegisterForm: React.FC<RegisterFormProps> = ({
  isDark,
  loading,
  regName,
  regEmail,
  regUsername,
  regPassword,
  usernameStatus,
  usernameHint,
  passwordEval,
  onChangeName,
  onChangeEmail,
  onChangeUsername,
  onChangePassword,
  onSubmit,
}) => {
  const [showPass, setShowPass] = useState(false);
  const baseInputClasses = isDark
    ? "border-zinc-800 bg-zinc-900/80 text-zinc-100 placeholder:text-zinc-600 focus:border-zinc-600"
    : "border-zinc-200 bg-zinc-50 text-zinc-900 placeholder:text-zinc-400 focus:border-zinc-400 focus:bg-white";

  return (
    <motion.form
      key="form-register"
      initial={{ opacity: 0, x: 14 }}
      animate={{ opacity: 1, x: 0 }}
      exit={{ opacity: 0, x: -14 }}
      transition={{ type: "spring", stiffness: 380, damping: 32 }}
      onSubmit={onSubmit}
      className="space-y-3.5"
    >
      <div className="space-y-1">
        <label
          htmlFor="reg-name"
          className={cn(
            "block text-xs font-medium",
            isDark ? "text-zinc-300" : "text-zinc-700",
          )}
        >
          Имя
        </label>
        <div className="relative">
          <User className="pointer-events-none absolute top-1/2 left-3.5 h-4 w-4 -translate-y-1/2 text-zinc-500" />
          <input
            id="reg-name"
            type="text"
            autoComplete="name"
            value={regName}
            onChange={(e) => onChangeName(e.target.value)}
            placeholder="name"
            className={cn(
              "h-10 w-full rounded-xl border pr-3.5 pl-10 text-sm outline-none transition-colors",
              baseInputClasses,
            )}
          />
        </div>
      </div>

      <div className="space-y-1">
        <label
          htmlFor="reg-email"
          className={cn(
            "block text-xs font-medium",
            isDark ? "text-zinc-300" : "text-zinc-700",
          )}
        >
          Почта
        </label>
        <div className="relative">
          <Mail className="pointer-events-none absolute top-1/2 left-3.5 h-4 w-4 -translate-y-1/2 text-zinc-500" />
          <input
            id="reg-email"
            type="email"
            autoComplete="email"
            value={regEmail}
            onChange={(e) => onChangeEmail(e.target.value)}
            placeholder="mail"
            className={cn(
              "h-10 w-full rounded-xl border pr-3.5 pl-10 text-sm outline-none transition-colors",
              baseInputClasses,
            )}
          />
        </div>
      </div>

      <div className="space-y-1">
        <div className="flex items-center justify-between">
          <label
            htmlFor="reg-username"
            className={cn(
              "block text-xs font-medium",
              isDark ? "text-zinc-300" : "text-zinc-700",
            )}
          >
            Имя пользователя
          </label>

          <AnimatePresence mode="wait">
            {usernameStatus !== "idle" && (
              <motion.span
                key={usernameStatus + usernameHint}
                initial={{ opacity: 0, y: -3 }}
                animate={{ opacity: 1, y: 0 }}
                exit={{ opacity: 0, y: -3 }}
                className={cn(
                  "inline-flex items-center gap-1 text-[11px] font-medium",
                  usernameStatus === "checking" && "text-zinc-400",
                  usernameStatus === "available" && "text-emerald-400",
                  (usernameStatus === "taken" || usernameStatus === "invalid") &&
                    "text-rose-400",
                )}
              >
                {usernameStatus === "checking" && (
                  <Loader2 className="h-3 w-3 animate-spin" />
                )}
                {usernameStatus === "available" && (
                  <Check className="h-3 w-3" />
                )}
                {(usernameStatus === "taken" ||
                  usernameStatus === "invalid") && (
                  <XCircle className="h-3 w-3" />
                )}
                <span>{usernameHint}</span>
              </motion.span>
            )}
          </AnimatePresence>
        </div>

        <div className="relative">
          <AtSign className="pointer-events-none absolute top-1/2 left-3.5 h-4 w-4 -translate-y-1/2 text-zinc-500" />
          <input
            id="reg-username"
            type="text"
            autoComplete="username"
            value={regUsername}
            onChange={(e) => onChangeUsername(e.target.value)}
            placeholder="username"
            className={cn(
              "h-10 w-full rounded-xl border pr-3.5 pl-10 font-mono text-sm outline-none transition-colors",
              getUsernameInputBorderClasses(usernameStatus, isDark),
            )}
          />
        </div>
      </div>

      <div className="space-y-2">
        <label
          htmlFor="reg-password"
          className={cn(
            "block text-xs font-medium",
            isDark ? "text-zinc-300" : "text-zinc-700",
          )}
        >
          Пароль
        </label>
        <div className="relative">
          <Lock className="pointer-events-none absolute top-1/2 left-3.5 h-4 w-4 -translate-y-1/2 text-zinc-500" />
          <input
            id="reg-password"
            type={showPass ? "text" : "password"}
            autoComplete="new-password"
            value={regPassword}
            onChange={(e) => onChangePassword(e.target.value)}
            placeholder="password"
            className={cn(
              "h-10 w-full rounded-xl border pr-10 pl-10 text-sm outline-none transition-colors",
              baseInputClasses,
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

        <PasswordStrengthHint
          isDark={isDark}
          isVisible={regPassword.length > 0}
          evaluation={passwordEval}
        />
      </div>

      <button
        type="submit"
        disabled={loading || usernameStatus === "taken"}
        className={cn(
          "mt-1 flex h-11 w-full items-center justify-center gap-2 rounded-xl text-sm font-semibold transition-all active:scale-[0.99] cursor-pointer disabled:opacity-50",
          isDark
            ? "bg-white text-zinc-950 hover:bg-zinc-200"
            : "bg-zinc-900 text-white hover:bg-zinc-800",
        )}
      >
        {loading ? (
          <Loader2 className="h-4 w-4 animate-spin" />
        ) : (
          <>
            <span>Создать аккаунт</span>
            <ArrowRight className="h-4 w-4" />
          </>
        )}
      </button>
    </motion.form>
  );
};

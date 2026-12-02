import React, { useState } from "react";
import { AnimatePresence, motion } from "framer-motion";
import {
  AlertCircle,
  ArrowRight,
  AtSign,
  Check,
  CheckCircle2,
  Eye,
  EyeOff,
  Loader2,
  Lock,
  Mail,
  User,
  XCircle,
} from "lucide-react";
import { cn } from "../../lib/utils";
import type { PasswordEvaluation, UsernameStatus } from "./passwordPolicy";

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

function getPasswordHintBannerClasses(
  ruleNoBadDigits: boolean,
  isPasswordFullyValid: boolean,
  isDark: boolean,
): string {
  if (!ruleNoBadDigits) {
    return isDark
      ? "border-rose-500/35 bg-rose-500/10 text-rose-300"
      : "border-rose-200 bg-rose-50 text-rose-700";
  }
  if (isPasswordFullyValid) {
    return isDark
      ? "border-emerald-500/30 bg-emerald-500/10 text-emerald-300"
      : "border-emerald-200 bg-emerald-50 text-emerald-700";
  }
  return isDark
    ? "border-zinc-800 bg-zinc-900/75 text-zinc-400"
    : "border-zinc-200 bg-zinc-100/80 text-zinc-600";
}

export interface LoginFormProps {
  isDark: boolean;
  loading: boolean;
  loginId: string;
  loginPassword: string;
  onChangeLoginId: (value: string) => void;
  onChangeLoginPassword: (value: string) => void;
  onForgotPassword: () => void;
  onSubmit: (e: React.FormEvent) => void;
}

export const LoginForm: React.FC<LoginFormProps> = ({
  isDark,
  loading,
  loginId,
  loginPassword,
  onChangeLoginId,
  onChangeLoginPassword,
  onForgotPassword,
  onSubmit,
}) => {
  const [showPass, setShowPass] = useState(false);

  return (
    <motion.form
      key="form-login"
      initial={{ opacity: 0, x: -14 }}
      animate={{ opacity: 1, x: 0 }}
      exit={{ opacity: 0, x: 14 }}
      transition={{ type: "spring", stiffness: 380, damping: 32 }}
      onSubmit={onSubmit}
      className="space-y-4"
    >
      <div className="space-y-1.5">
        <label
          htmlFor="login-identifier"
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
            id="login-identifier"
            type="text"
            autoComplete="username"
            value={loginId}
            onChange={(e) => onChangeLoginId(e.target.value)}
            placeholder="username / mail"
            className={cn(
              "h-11 w-full rounded-xl border pr-3.5 pl-10 text-sm outline-none transition-colors",
              isDark
                ? "border-zinc-800 bg-zinc-900/80 text-zinc-100 placeholder:text-zinc-600 focus:border-zinc-600"
                : "border-zinc-200 bg-zinc-50 text-zinc-900 placeholder:text-zinc-400 focus:border-zinc-400 focus:bg-white",
            )}
          />
        </div>
      </div>

      <div className="space-y-1.5">
        <div className="flex items-center justify-between">
          <label
            htmlFor="login-password"
            className={cn(
              "block text-xs font-medium",
              isDark ? "text-zinc-300" : "text-zinc-700",
            )}
          >
            Пароль
          </label>
          <button
            type="button"
            onClick={onForgotPassword}
            className={cn(
              "text-xs font-medium transition-colors cursor-pointer",
              isDark
                ? "text-zinc-400 hover:text-zinc-200"
                : "text-zinc-500 hover:text-zinc-900",
            )}
          >
            Забыли пароль?
          </button>
        </div>
        <div className="relative">
          <Lock className="pointer-events-none absolute top-1/2 left-3.5 h-4 w-4 -translate-y-1/2 text-zinc-500" />
          <input
            id="login-password"
            type={showPass ? "text" : "password"}
            autoComplete="current-password"
            value={loginPassword}
            onChange={(e) => onChangeLoginPassword(e.target.value)}
            placeholder="password"
            className={cn(
              "h-11 w-full rounded-xl border pr-10 pl-10 text-sm outline-none transition-colors",
              isDark
                ? "border-zinc-800 bg-zinc-900/80 text-zinc-100 placeholder:text-zinc-600 focus:border-zinc-600"
                : "border-zinc-200 bg-zinc-50 text-zinc-900 placeholder:text-zinc-400 focus:border-zinc-400 focus:bg-white",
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
            <span>Войти</span>
            <ArrowRight className="h-4 w-4" />
          </>
        )}
      </button>
    </motion.form>
  );
};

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
  const {
    ruleNoBadDigits,
    missingRequirements,
    isPasswordFullyValid,
    bar1Fill,
    bar2Fill,
    bar3Fill,
  } = passwordEval;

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

        <AnimatePresence initial={false}>
          {regPassword.length > 0 && (
            <motion.div
              key="pwd-battery-hint"
              initial={{ opacity: 0, height: 0, marginTop: 0 }}
              animate={{ opacity: 1, height: "auto", marginTop: 8 }}
              exit={{ opacity: 0, height: 0, marginTop: 0 }}
              transition={{ type: "spring", stiffness: 340, damping: 30 }}
              className="overflow-hidden"
            >
              <div className="space-y-2 pt-0.5">
                <div className="grid grid-cols-3 gap-2">
                  {[
                    {
                      id: "bar-1",
                      fill: bar1Fill,
                      gradient:
                        "linear-gradient(90deg, #ef4444 0%, #f97316 100%)",
                    },
                    {
                      id: "bar-2",
                      fill: bar2Fill,
                      gradient:
                        "linear-gradient(90deg, #f97316 0%, #eab308 55%, #22c55e 100%)",
                    },
                    {
                      id: "bar-3",
                      fill: bar3Fill,
                      gradient:
                        "linear-gradient(90deg, #22c55e 0%, #10b981 100%)",
                    },
                  ].map((seg) => (
                    <div
                      key={seg.id}
                      className={cn(
                        "h-2 w-full overflow-hidden rounded-full",
                        isDark ? "bg-zinc-800/90" : "bg-zinc-200",
                      )}
                    >
                      <motion.div
                        initial={{ width: "0%" }}
                        animate={{ width: `${seg.fill}%` }}
                        transition={{
                          type: "spring",
                          stiffness: 260,
                          damping: 28,
                        }}
                        className="h-full rounded-full"
                        style={{ background: seg.gradient }}
                      />
                    </div>
                  ))}
                </div>

                <motion.div
                  layout
                  className={cn(
                    "flex items-start gap-2 rounded-xl border px-3 py-2 text-[11px] leading-snug transition-colors",
                    getPasswordHintBannerClasses(
                      ruleNoBadDigits,
                      isPasswordFullyValid,
                      isDark,
                    ),
                  )}
                >
                  {isPasswordFullyValid ? (
                    <>
                      <CheckCircle2 className="mt-0.5 h-3.5 w-3.5 shrink-0 text-emerald-400" />
                      <span>Надёжный пароль — все требования выполнены</span>
                    </>
                  ) : (
                    <>
                      <AlertCircle
                        className={cn(
                          "mt-0.5 h-3.5 w-3.5 shrink-0",
                          !ruleNoBadDigits ? "text-rose-400" : "text-amber-400",
                        )}
                      />
                      <span>
                        <strong
                          className={
                            isDark ? "text-zinc-200" : "text-zinc-800"
                          }
                        >
                          Добавьте:{" "}
                        </strong>
                        {missingRequirements.join(" • ")}
                      </span>
                    </>
                  )}
                </motion.div>
              </div>
            </motion.div>
          )}
        </AnimatePresence>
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

import React, { useState } from "react";
import { motion } from "framer-motion";
import { ArrowRight, AtSign, Eye, EyeOff, Loader2, Lock } from "lucide-react";
import { cn } from "../../lib/utils";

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

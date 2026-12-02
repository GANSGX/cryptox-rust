import React, { useEffect, useState } from "react";
import { AnimatePresence, motion } from "framer-motion";
import { AlertCircle, CheckCircle2, Moon, Sun } from "lucide-react";
import cryptoxLogoUrl from "../../assets/cryptox-logo.jpg";
import { TelegramPatternWallpapers } from "../../components/TelegramPatternWallpapers";
import { callClientWireProtobuf, ClientWireOp } from "../../lib/protoWire";
import { cn } from "../../lib/utils";
import { LoginForm, RegisterForm } from "./LoginRegisterForms";
import {
  evaluatePasswordStrength,
  type AuthView,
  type UsernameStatus,
} from "./passwordPolicy";
import {
  RecoverPasswordForm,
  RecoveryKeyIssuedCard,
} from "./RecoveryKeyFlows";

function getAuthTabTextClasses(isActive: boolean, isDark: boolean): string {
  if (isActive) {
    return isDark ? "text-white" : "text-zinc-950";
  }
  return isDark
    ? "text-zinc-400 hover:text-zinc-200"
    : "text-zinc-500 hover:text-zinc-900";
}

const CryptoXBrandLogo: React.FC<{ isDark: boolean }> = ({ isDark }) => (
  <div className="flex flex-col items-center justify-center select-none">
    <div
      className={cn(
        "relative h-16 w-16 overflow-hidden rounded-[18px] border shadow-md",
        isDark ? "border-zinc-700/80" : "border-zinc-300",
      )}
    >
      <img
        src={cryptoxLogoUrl}
        alt="CryptoX"
        className="h-full w-full object-cover scale-[1.42]"
        draggable={false}
      />
    </div>
  </div>
);

export interface AuthScreenProps {
  theme: "dark" | "light";
  onToggleTheme: (e: React.MouseEvent<HTMLButtonElement>) => void;
  onAuthenticated: (username: string) => void;
}

export const AuthScreen: React.FC<AuthScreenProps> = ({
  theme,
  onToggleTheme,
  onAuthenticated,
}) => {
  const isDark = theme === "dark";

  const [view, setView] = useState<AuthView>("login");
  const [loading, setLoading] = useState(false);
  const [errorMsg, setErrorMsg] = useState<string | null>(null);
  const [successMsg, setSuccessMsg] = useState<string | null>(null);

  const [loginId, setLoginId] = useState("");
  const [loginPassword, setLoginPassword] = useState("");

  const [regName, setRegName] = useState("");
  const [regEmail, setRegEmail] = useState("");
  const [regUsername, setRegUsername] = useState("");
  const [regPassword, setRegPassword] = useState("");

  const [usernameStatus, setUsernameStatus] = useState<UsernameStatus>("idle");
  const [usernameHint, setUsernameHint] = useState<string>("");

  const [issuedRecoveryKey, setIssuedRecoveryKey] = useState("");
  const [registeredUsername, setRegisteredUsername] = useState("");

  const [recId, setRecId] = useState("");
  const [recKey, setRecKey] = useState("");
  const [recNewPassword, setRecNewPassword] = useState("");

  const passwordEval = evaluatePasswordStrength(regPassword);

  useEffect(() => {
    if (view !== "register") return;
    const raw = regUsername.trim().replace(/^@/, "").toLowerCase();
    if (!raw) {
      setUsernameStatus("idle");
      setUsernameHint("");
      return;
    }
    if (raw.length < 3) {
      setUsernameStatus("invalid");
      setUsernameHint("Минимум 3 символа");
      return;
    }
    if (!/^[a-z0-9_.-]+$/.test(raw)) {
      setUsernameStatus("invalid");
      setUsernameHint("Латиница, цифры, _ . -");
      return;
    }

    setUsernameStatus("checking");
    setUsernameHint("Проверка...");
    let cancelled = false;

    const timer = window.setTimeout(async () => {
      try {
        const resp = await callClientWireProtobuf({
          op: ClientWireOp.CheckUsername,
          caller_username: raw,
        });
        if (cancelled) return;
        if (resp.ok) {
          setUsernameStatus("available");
          setUsernameHint("Свободен");
        } else {
          setUsernameStatus("taken");
          setUsernameHint(resp.error_message || "Уже занят");
        }
      } catch {
        if (!cancelled) {
          setUsernameStatus("idle");
          setUsernameHint("");
        }
      }
    }, 200);

    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, [regUsername, view]);

  const switchAuthView = (next: AuthView) => {
    setErrorMsg(null);
    setSuccessMsg(null);
    setView(next);
  };

  const handleLogin = async (e: React.FormEvent) => {
    e.preventDefault();
    setErrorMsg(null);
    if (!loginId.trim()) {
      setErrorMsg("Укажите username или mail");
      return;
    }
    if (!loginPassword) {
      setErrorMsg("Укажите password");
      return;
    }

    setLoading(true);
    try {
      const resp = await callClientWireProtobuf({
        op: ClientWireOp.Login,
        caller_username: loginId.trim(),
        password: loginPassword,
      });
      if (!resp.ok) {
        setErrorMsg(resp.error_message || "Неверный логин или пароль");
        return;
      }
      onAuthenticated(resp.username);
    } catch {
      setErrorMsg("Не удалось связаться с сервером по бинарному каналу Protobuf");
    } finally {
      setLoading(false);
    }
  };

  const handleRegister = async (e: React.FormEvent) => {
    e.preventDefault();
    setErrorMsg(null);

    if (!regName.trim()) {
      setErrorMsg("Укажите имя");
      return;
    }
    if (!regEmail.trim() || !regEmail.includes("@") || !regEmail.includes(".")) {
      setErrorMsg("Укажите корректный mail");
      return;
    }
    if (!regUsername.trim() || regUsername.trim().replace(/^@/, "").length < 3) {
      setErrorMsg("Username должен содержать минимум 3 символа");
      return;
    }
    if (usernameStatus === "taken") {
      setErrorMsg("Этот username уже занят, выберите другой");
      return;
    }
    if (!passwordEval.isPasswordFullyValid) {
      setErrorMsg(
        passwordEval.missingRequirements.length > 0
          ? `Пароль: ${passwordEval.missingRequirements.join(", ")}`
          : "Пароль не соответствует требованиям безопасности",
      );
      return;
    }

    setLoading(true);
    try {
      const resp = await callClientWireProtobuf({
        op: ClientWireOp.Register,
        display_name: regName.trim(),
        email: regEmail.trim(),
        caller_username: regUsername.trim(),
        password: regPassword,
      });
      if (!resp.ok) {
        setErrorMsg(resp.error_message || "Не удалось создать аккаунт");
        return;
      }
      setRegisteredUsername(resp.username);
      setIssuedRecoveryKey(resp.recovery_key);
      switchAuthView("recovery-issued");
    } catch {
      setErrorMsg("Не удалось связаться с сервером по бинарному каналу Protobuf");
    } finally {
      setLoading(false);
    }
  };

  const handleRecoverPassword = async (e: React.FormEvent) => {
    e.preventDefault();
    setErrorMsg(null);
    setSuccessMsg(null);

    if (!recId.trim() || !recKey.trim() || !recNewPassword) {
      setErrorMsg("Заполните все поля для восстановления доступа");
      return;
    }
    if (recNewPassword.length < 6) {
      setErrorMsg("Новый пароль должен содержать минимум 6 символов");
      return;
    }

    setLoading(true);
    try {
      const resp = await callClientWireProtobuf({
        op: ClientWireOp.RecoverPassword,
        caller_username: recId.trim(),
        recovery_key: recKey.trim(),
        password: recNewPassword,
      });
      if (!resp.ok) {
        setErrorMsg(resp.error_message || "Не удалось восстановить пароль");
        return;
      }
      setSuccessMsg("Пароль обновлён, сейф ключей перешифрован");
      window.setTimeout(() => onAuthenticated(resp.username), 800);
    } catch {
      setErrorMsg("Не удалось связаться с сервером по бинарному каналу Protobuf");
    } finally {
      setLoading(false);
    }
  };

  return (
    <div
      className={cn(
        "relative flex min-h-screen w-full items-center justify-center overflow-hidden px-4 py-10",
        isDark ? "bg-[#09090b] text-zinc-50" : "bg-[#f3f3f6] text-zinc-950",
      )}
    >
      <TelegramPatternWallpapers theme={theme} />

      <div className="fixed top-5 right-6 z-20">
        <button
          type="button"
          onClick={onToggleTheme}
          title={isDark ? "Светлая тема" : "Тёмная тема"}
          aria-label="Переключить тему оформления"
          className={cn(
            "flex h-10 w-10 items-center justify-center rounded-full border transition-transform active:scale-95 cursor-pointer",
            isDark
              ? "border-zinc-800 bg-[#141417]/90 text-zinc-200 hover:bg-zinc-800 hover:text-white"
              : "border-zinc-200/90 bg-white/90 text-zinc-700 hover:bg-zinc-100 hover:text-zinc-950",
          )}
        >
          {isDark ? <Sun className="h-4 w-4" /> : <Moon className="h-4 w-4" />}
        </button>
      </div>

      <motion.div
        layout
        transition={{
          layout: { type: "spring", stiffness: 340, damping: 32, mass: 0.8 },
        }}
        className={cn(
          "relative z-10 w-full max-w-[400px] overflow-hidden rounded-3xl border p-7",
          isDark
            ? "border-zinc-800/90 bg-[#121215]/95"
            : "border-zinc-200/90 bg-white/95",
        )}
      >
        <div className="mb-5">
          <CryptoXBrandLogo isDark={isDark} />
        </div>

        {(view === "login" || view === "register") && (
          <div
            className={cn(
              "relative mb-5 grid grid-cols-2 rounded-2xl p-1 border",
              isDark
                ? "border-zinc-800/80 bg-zinc-950/90"
                : "border-zinc-200/80 bg-zinc-100",
            )}
          >
            {(
              [
                { id: "login", label: "Вход" },
                { id: "register", label: "Регистрация" },
              ] as const
            ).map((tab) => {
              const isActive = view === tab.id;
              return (
                <button
                  key={tab.id}
                  type="button"
                  onClick={() => switchAuthView(tab.id)}
                  className={cn(
                    "relative z-10 rounded-xl py-2 text-xs font-semibold transition-colors duration-200 cursor-pointer",
                    getAuthTabTextClasses(isActive, isDark),
                  )}
                >
                  {isActive && (
                    <motion.div
                      layoutId="auth-sliding-pill"
                      transition={{
                        type: "spring",
                        stiffness: 400,
                        damping: 33,
                        mass: 0.75,
                      }}
                      className={cn(
                        "absolute inset-0 -z-10 rounded-xl border",
                        isDark
                          ? "border-zinc-700/70 bg-zinc-800/95"
                          : "border-zinc-200/90 bg-white shadow-xs",
                      )}
                    />
                  )}
                  {tab.label}
                </button>
              );
            })}
          </div>
        )}

        <AnimatePresence mode="popLayout">
          {errorMsg && (
            <motion.div
              key="err-banner"
              initial={{ opacity: 0, y: -6, scale: 0.98 }}
              animate={{ opacity: 1, y: 0, scale: 1 }}
              exit={{ opacity: 0, y: -6, scale: 0.98 }}
              transition={{ duration: 0.16 }}
              className={cn(
                "mb-4 flex items-center gap-2.5 rounded-xl border px-3.5 py-2.5 text-xs font-medium",
                isDark
                  ? "border-red-500/30 bg-red-500/10 text-red-300"
                  : "border-red-200 bg-red-50 text-red-600",
              )}
            >
              <AlertCircle className="h-4 w-4 shrink-0" />
              <span>{errorMsg}</span>
            </motion.div>
          )}

          {successMsg && (
            <motion.div
              key="ok-banner"
              initial={{ opacity: 0, y: -6, scale: 0.98 }}
              animate={{ opacity: 1, y: 0, scale: 1 }}
              exit={{ opacity: 0, y: -6, scale: 0.98 }}
              transition={{ duration: 0.16 }}
              className={cn(
                "mb-4 flex items-center gap-2.5 rounded-xl border px-3.5 py-2.5 text-xs font-medium",
                isDark
                  ? "border-emerald-500/30 bg-emerald-500/10 text-emerald-300"
                  : "border-emerald-200 bg-emerald-50 text-emerald-700",
              )}
            >
              <CheckCircle2 className="h-4 w-4 shrink-0" />
              <span>{successMsg}</span>
            </motion.div>
          )}
        </AnimatePresence>

        <AnimatePresence mode="wait" initial={false}>
          {view === "login" && (
            <LoginForm
              isDark={isDark}
              loading={loading}
              loginId={loginId}
              loginPassword={loginPassword}
              onChangeLoginId={setLoginId}
              onChangeLoginPassword={setLoginPassword}
              onForgotPassword={() => {
                setRecId(loginId);
                switchAuthView("recover-password");
              }}
              onSubmit={handleLogin}
            />
          )}

          {view === "register" && (
            <RegisterForm
              isDark={isDark}
              loading={loading}
              regName={regName}
              regEmail={regEmail}
              regUsername={regUsername}
              regPassword={regPassword}
              usernameStatus={usernameStatus}
              usernameHint={usernameHint}
              passwordEval={passwordEval}
              onChangeName={setRegName}
              onChangeEmail={setRegEmail}
              onChangeUsername={setRegUsername}
              onChangePassword={setRegPassword}
              onSubmit={handleRegister}
            />
          )}

          {view === "recovery-issued" && (
            <RecoveryKeyIssuedCard
              isDark={isDark}
              registeredUsername={registeredUsername}
              issuedRecoveryKey={issuedRecoveryKey}
              onContinueToMessenger={() => onAuthenticated(registeredUsername)}
            />
          )}

          {view === "recover-password" && (
            <RecoverPasswordForm
              isDark={isDark}
              loading={loading}
              recId={recId}
              recKey={recKey}
              recNewPassword={recNewPassword}
              onChangeRecId={setRecId}
              onChangeRecKey={setRecKey}
              onChangeRecNewPassword={setRecNewPassword}
              onBackToLogin={() => switchAuthView("login")}
              onSubmit={handleRecoverPassword}
            />
          )}
        </AnimatePresence>
      </motion.div>
    </div>
  );
};

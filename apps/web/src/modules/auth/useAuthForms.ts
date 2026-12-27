import React, { useEffect, useMemo, useState } from "react";
import { login, normalizeUsername, recover, register } from "../../lib/authApi";
import { errorText } from "../../lib/errors";
import { callClientWireProtobuf, ClientWireOp } from "../../lib/protoWire";
import { evaluatePasswordStrength } from "../shared/passwordPolicy";

export type AuthView = "login" | "register" | "recovery-issued" | "recover-password";

export type UsernameStatus = "idle" | "checking" | "available" | "taken" | "invalid";

/** Поля, проверки и отправка форм входа, регистрации и восстановления. */
export function useAuthForms(onAuthenticated: (username: string) => void) {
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

  const passwordEval = useMemo(
    () => evaluatePasswordStrength(regPassword, [regUsername, regName, regEmail]),
    [regPassword, regUsername, regName, regEmail],
  );

  useEffect(() => {
    if (view !== "register") return;
    const raw = normalizeUsername(regUsername);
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
    if (!/^[a-z0-9_]+$/.test(raw)) {
      setUsernameStatus("invalid");
      setUsernameHint("Латиница, цифры, _");
      return;
    }

    setUsernameStatus("checking");
    setUsernameHint("Проверка...");
    let cancelled = false;

    const timer = window.setTimeout(async () => {
      const resp = await callClientWireProtobuf({
        op: ClientWireOp.CheckUsername,
        caller_username: raw,
      });
      if (cancelled) return;
      if (resp.is_offline) {
        setUsernameStatus("idle");
        setUsernameHint("");
      } else if (resp.ok) {
        setUsernameStatus("available");
        setUsernameHint("Свободен");
      } else {
        setUsernameStatus("taken");
        setUsernameHint(resp.error_message || "Уже занят");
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
      onAuthenticated(await login(loginId, loginPassword));
    } catch (err) {
      setErrorMsg(errorText(err, "Не удалось войти"));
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
      const recoveryKey = await register({
        username: regUsername,
        email: regEmail.trim(),
        displayName: regName.trim(),
        password: regPassword,
      });
      setRegisteredUsername(normalizeUsername(regUsername));
      setIssuedRecoveryKey(recoveryKey);
      switchAuthView("recovery-issued");
    } catch (err) {
      setErrorMsg(errorText(err, "Не удалось создать аккаунт"));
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
    const recPasswordEval = evaluatePasswordStrength(recNewPassword, [recId]);
    if (!recPasswordEval.isPasswordFullyValid) {
      setErrorMsg(`Пароль: ${recPasswordEval.missingRequirements.join(", ")}`);
      return;
    }

    setLoading(true);
    try {
      const username = await recover(recId, recKey, recNewPassword);
      setSuccessMsg("Пароль обновлён, переписка на месте");
      window.setTimeout(() => onAuthenticated(username), 800);
    } catch (err) {
      setErrorMsg(errorText(err, "Не удалось восстановить пароль"));
    } finally {
      setLoading(false);
    }
  };

  return {
    view,
    loading,
    errorMsg,
    successMsg,
    loginId,
    setLoginId,
    loginPassword,
    setLoginPassword,
    regName,
    setRegName,
    regEmail,
    setRegEmail,
    regUsername,
    setRegUsername,
    regPassword,
    setRegPassword,
    usernameStatus,
    usernameHint,
    issuedRecoveryKey,
    registeredUsername,
    recId,
    setRecId,
    recKey,
    setRecKey,
    recNewPassword,
    setRecNewPassword,
    passwordEval,
    switchAuthView,
    handleLogin,
    handleRegister,
    handleRecoverPassword,
  };
}

import { loadCrypto, type Account } from "./e2ee/crypto";
import { loadDeviceState, wipeDeviceState } from "./e2ee/keyStore";
import { PeerPins } from "./e2ee/peerPins";
import { currentSession, SecureSession, setCurrentSession } from "./e2ee/secureSession";
import { ClientError } from "./errors";
import {
  callClientWireProtobuf,
  callServer,
  ClientWireOp,
  CredentialKind,
  type AuthRequest,
  type AuthResponse,
  type ClientWireOpCode,
  type ClientWireResponse,
} from "./protoWire";
import { serverNow } from "./serverClock";

export interface NewAccount {
  username: string;
  email: string;
  displayName: string;
  password: string;
}

export type RestoreResult =
  | { status: "signed-in"; username: string }
  | { status: "signed-out" }
  | { status: "offline" };

const NO_DATA = new Uint8Array(0);

type SignedReply = ClientWireResponse & { auth: AuthResponse };

/** Один и тот же пароль на разных клавиатурах может состоять из разных символов Юникода. */
export const samePassword = (password: string) => password.normalize("NFKC");

export function normalizeUsername(raw: string): string {
  return raw.trim().replace(/^@/, "").toLowerCase();
}

/** Обработка пароля занимает поток на доли секунды: сначала браузер рисует индикатор. */
export function afterPaint(): Promise<void> {
  return new Promise((resolve) => {
    window.setTimeout(resolve, 50);
  });
}

export async function authStep(
  op: ClientWireOpCode,
  login: string,
  auth: AuthRequest,
): Promise<SignedReply> {
  const resp = await callServer({ op, caller_username: login, auth });
  if (!resp.auth) throw new ClientError("Сервер ответил некорректно");
  return { ...resp, auth: resp.auth };
}

async function openSession(session: SecureSession): Promise<void> {
  setCurrentSession(session);
  try {
    await session.keepLocally(NO_DATA);
  } catch {
    // Приватное окно без хранилища: сеанс живет до закрытия вкладки
  }
}

/** Регистрирует аккаунт. Возвращает ключ восстановления: сервер его не знает. */
export async function register(input: NewAccount): Promise<string> {
  const crypto = await loadCrypto();
  const username = normalizeUsername(input.username);
  const secret = samePassword(input.password);
  const recoveryKey = crypto.generate_recovery_key();
  const password = new crypto.CredentialSetup(secret, false);
  const recovery = new crypto.CredentialSetup(recoveryKey, true);
  const started = await authStep(ClientWireOp.StartRegister, username, {
    opaque_message: password.message,
    opaque_recovery_message: recovery.message,
    email: input.email,
  });

  await afterPaint();
  const account = crypto.create_account(started.auth.tenant_id, username, serverNow());
  const passwordDone = password.finish(account, started.auth.opaque_message);
  await afterPaint();
  const recoveryDone = recovery.finish(account, started.auth.opaque_recovery_message);
  try {
    await callServer({
      op: ClientWireOp.FinishRegister,
      caller_username: username,
      private_data: PeerPins.firstVersion(account),
      auth: {
        opaque_message: passwordDone.record,
        opaque_recovery_message: recoveryDone.record,
        email: input.email,
        display_name: input.displayName,
        public_keys: account.public_keys(),
        password_vault: passwordDone.vault,
        recovery_vault: recoveryDone.vault,
      },
    });
  } catch (err) {
    if (!(err instanceof ClientError) || !err.isOffline) throw err;
    // Ответ мог потеряться уже после создания аккаунта: тогда обычный вход удастся
    await login(username, input.password);
    return recoveryKey;
  }
  await openSession(await SecureSession.startNew(username, account));
  return recoveryKey;
}

interface ProvenLogin {
  username: string;
  account: Account;
  resetTicket: Uint8Array;
}

/** Доказывает серверу знание секрета, не показывая его, и открывает сейф с ключами. */
async function prove(identifier: string, secret: string, isRecovery: boolean): Promise<ProvenLogin> {
  const crypto = await loadCrypto();
  const credential = isRecovery ? CredentialKind.RecoveryKey : CredentialKind.Password;
  const flow = new crypto.LoginFlow(secret, isRecovery);
  try {
    const started = await authStep(ClientWireOp.StartLogin, identifier, {
      credential,
      opaque_message: flow.message,
    });
    await afterPaint();
    let proof: Uint8Array;
    try {
      proof = flow.prove(started.auth.opaque_message);
    } catch {
      const what = isRecovery ? "ключ восстановления" : "пароль";
      throw new ClientError(`Неверный логин или ${what}`);
    }
    const done = await authStep(ClientWireOp.FinishLogin, identifier, {
      credential,
      login_id: started.auth.login_id,
      opaque_message: proof,
    });
    const { vault, previous_masters: previousMasters } = done.auth;
    const account = flow.open_account(done.public_keys, previousMasters, vault);
    if (account.username() !== done.username) throw new ClientError("Сервер прислал чужие ключи");
    return {
      username: done.username,
      account,
      resetTicket: done.auth.login_id,
    };
  } finally {
    flow.free();
  }
}

/** Вход по имени или почте. Возвращает имя аккаунта. */
export async function login(identifier: string, password: string): Promise<string> {
  const proven = await prove(identifier.trim(), samePassword(password), false);
  await openSession(await SecureSession.start(proven.username, proven.account, NO_DATA));
  return proven.username;
}

/**
 * Вход по ключу восстановления и новый пароль. Старые сеансы закрываются, а ключи аккаунта
 * меняются: если пароль украли, прежние ключи знает и вор.
 */
export async function recover(
  identifier: string,
  recoveryKey: string,
  newPassword: string,
): Promise<string> {
  const crypto = await loadCrypto();
  const { username, account: old, resetTicket } = await prove(identifier.trim(), recoveryKey, true);
  const account = old.rotate();
  old.free();
  const password = new crypto.CredentialSetup(samePassword(newPassword), false);
  const recovery = new crypto.CredentialSetup(recoveryKey, true);
  const started = await authStep(ClientWireOp.StartPasswordReset, username, {
    login_id: resetTicket,
    opaque_message: password.message,
    opaque_recovery_message: recovery.message,
  });
  await afterPaint();
  const passwordDone = password.finish(account, started.auth.opaque_message);
  await afterPaint();
  const recoveryDone = recovery.finish(account, started.auth.opaque_recovery_message);
  try {
    await callServer({
      op: ClientWireOp.FinishPasswordReset,
      caller_username: username,
      private_data: PeerPins.firstVersion(account),
      auth: {
        login_id: resetTicket,
        opaque_message: passwordDone.record,
        opaque_recovery_message: recoveryDone.record,
        public_keys: account.public_keys(),
        password_vault: passwordDone.vault,
        recovery_vault: recoveryDone.vault,
        previous_master: account.last_previous_master(),
      },
    });
  } catch (err) {
    if (!(err instanceof ClientError) || !err.isOffline) throw err;
    // Ответ мог потеряться уже после смены: тогда новый пароль подойдет
    return login(username, newPassword);
  }
  await openSession(await SecureSession.startNew(username, account));
  return username;
}

let restoring: Promise<RestoreResult> | undefined;

/**
 * Продолжает сеанс после перезагрузки страницы ключами с этого устройства. Одновременные вызовы
 * получают один сеанс: второй подменил бы тот, за которым уже следит экран.
 */
export function restoreSession(): Promise<RestoreResult> {
  restoring ??= openSavedSession().finally(() => {
    restoring = undefined;
  });
  return restoring;
}

async function openSavedSession(): Promise<RestoreResult> {
  const resp = await callClientWireProtobuf({ op: ClientWireOp.GetState });
  if (resp.is_offline) return { status: "offline" };
  if (!resp.ok || !resp.username) return { status: "signed-out" };
  const saved = await loadDeviceState(resp.username);
  if (!saved) {
    // Без ключей переписку не прочитать: нужен вход по паролю
    await endServerSession().catch(() => undefined);
    return { status: "signed-out" };
  }
  try {
    const crypto = await loadCrypto();
    const account = crypto.Account.restore(
      saved.master_secret,
      saved.public_keys,
      saved.previous_masters,
    );
    setCurrentSession(await SecureSession.start(resp.username, account, saved.private_data));
    return { status: "signed-in", username: resp.username };
  } catch (err) {
    // Сбой сервера не повод стирать ключи. Закрытый сеанс проверит следующая попытка
    if (err instanceof ClientError) return { status: "offline" };
    // Данные на устройстве испорчены: нужен вход по паролю
    await wipeDeviceState(resp.username);
    return { status: "signed-out" };
  }
}

/** Cookie `HttpOnly`, поэтому удалить ее может только сервер. */
async function endServerSession(): Promise<void> {
  const res = await fetch("/api/auth/logout", { method: "POST" });
  if (!res.ok) throw new Error(`logout failed: ${res.status}`);
}

/** Выход: сервер закрывает сеанс, ключи и переписка стираются с устройства. */
export async function signOut(): Promise<void> {
  try {
    await endServerSession();
  } catch {
    // Стереть только ключи мало: вход остался бы открытым на сервере
    throw new ClientError("Нет связи с сервером. Повторите, когда она появится", true);
  }
  await forgetKeys();
}

/** Стирает ключи с устройства. Вызывается и тогда, когда сеанс закрыл сервер. */
export async function forgetKeys(): Promise<void> {
  let username: string | undefined;
  try {
    username = currentSession().username;
  } catch {
    // Сеанс еще не открыт: стираем все, что осталось на устройстве
  }
  setCurrentSession(null);
  await wipeDeviceState(username);
}

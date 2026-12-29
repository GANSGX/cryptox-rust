import { afterPaint, authStep, samePassword } from "./authApi";
import { loadCrypto } from "./e2ee/crypto";
import { currentSession } from "./e2ee/secureSession";
import { ClientError } from "./errors";
import { ClientWireOp, type AuthRequest, type WireDevice, type WireLoginNotice } from "./protoWire";

export interface DeviceList {
  /** Первым идёт это устройство. */
  devices: WireDevice[];
  /** Вход новый: до этого времени нельзя менять пароль и завершать более ранние. Ноль: можно. */
  limitedUntilMs: number;
  /** Чья база городов: её владелец просит ссылку рядом с местом. */
  placeSource: string;
}

let ownName: Promise<string> | undefined;

/** Имя, под которым человека знают другие. `isFresh` спрашивает сервер заново. */
export function fetchOwnName(isFresh = false): Promise<string> {
  const session = currentSession();
  if (isFresh) ownName = undefined;
  ownName ??= session.call({ op: ClientWireOp.GetState }).then((resp) => resp.display_name);
  return ownName.catch(() => {
    ownName = undefined;
    return session.username;
  });
}

/** Меняет имя. Возвращает его таким, каким его сохранил сервер. */
export async function changeOwnName(name: string): Promise<string> {
  const resp = await currentSession().call({
    op: ClientWireOp.ChangeDisplayName,
    display_name: name,
  });
  ownName = Promise.resolve(resp.display_name);
  return resp.display_name;
}

export async function fetchDevices(): Promise<DeviceList> {
  const resp = await currentSession().call({ op: ClientWireOp.ListDevices });
  return {
    devices: resp.devices,
    limitedUntilMs: resp.limited_until_ms,
    placeSource: resp.place_source,
  };
}

export async function endDevice(id: Uint8Array): Promise<void> {
  await currentSession().call({ op: ClientWireOp.EndDevice, device_id: id });
}

export async function endOtherDevices(): Promise<void> {
  await currentSession().call({ op: ClientWireOp.EndOtherDevices });
}

/** Уведомления о входах, от старых к новым. */
export async function fetchLoginNotices(): Promise<{
  notices: WireLoginNotice[];
  placeSource: string;
}> {
  const resp = await currentSession().call({ op: ClientWireOp.FetchLoginNotices });
  return { notices: resp.login_notices, placeSource: resp.place_source };
}

/** «Это я»: хозяин подтверждает вход с другого устройства. */
export async function confirmLogin(id: Uint8Array): Promise<void> {
  await currentSession().call({ op: ClientWireOp.ConfirmLogin, device_id: id });
}

/** Доказывает знание старого пароля и готовит новый. Самих паролей сервер не получает. */
async function preparePassword(oldPassword: string, newPassword: string): Promise<AuthRequest> {
  const { username, account } = currentSession();
  const crypto = await loadCrypto();
  const proof = new crypto.LoginFlow(samePassword(oldPassword), false);
  const setup = new crypto.CredentialSetup(samePassword(newPassword), false);
  try {
    const { auth } = await authStep(ClientWireOp.StartPasswordChange, username, {
      opaque_message: proof.message,
      opaque_new_password: setup.message,
    });
    await afterPaint();
    let proven: Uint8Array;
    try {
      proven = proof.prove(auth.opaque_message);
    } catch {
      throw new ClientError("Старый пароль неверный");
    }
    await afterPaint();
    const { record, vault } = setup.finish(account, auth.opaque_new_password);
    return {
      login_id: auth.login_id,
      opaque_message: proven,
      opaque_new_password: record,
      password_vault: vault,
    };
  } finally {
    proof.free();
    setup.free();
  }
}

/** Меняет пароль. Остальные устройства выходят, ключ восстановления остаётся прежним. */
export async function changePassword(oldPassword: string, newPassword: string): Promise<void> {
  const auth = await preparePassword(oldPassword, newPassword);
  try {
    await currentSession().call({ op: ClientWireOp.FinishPasswordChange, auth });
  } catch (err) {
    if (!(err instanceof ClientError) || !err.isOffline) throw err;
    // Ответ мог потеряться уже после смены: тогда сервер признает новый пароль
    await preparePassword(newPassword, newPassword).catch(() => {
      throw err;
    });
  }
}

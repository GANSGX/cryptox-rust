import { callClientWireProtobuf, ClientWireOp } from "./protoWire";

/** Имя вошедшего пользователя по cookie сессии или `null`, если нужен вход. */
export async function fetchSessionUsername(): Promise<string | null> {
  try {
    const resp = await callClientWireProtobuf({ op: ClientWireOp.GetState });
    return resp.ok && resp.username ? resp.username : null;
  } catch {
    return null;
  }
}

/** Завершает сессию на сервере. Cookie `HttpOnly`, поэтому удалить ее может только он. */
export async function endSession(): Promise<void> {
  const res = await fetch("/api/auth/logout", { method: "POST" });
  if (!res.ok) throw new Error(`logout failed: ${res.status}`);
}

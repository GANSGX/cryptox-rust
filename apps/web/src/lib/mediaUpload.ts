import { callClientWireProtobuf, ClientWireOp, type ClientWireRequest } from "./protoWire";

const MAX_ATTEMPTS = 4;
const RETRY_BASE_MS = 500;

/** Загружает часть медиа. При обрыве связи повторяет: сервер принимает ту же часть еще раз. */
export async function uploadMediaChunk(chunk: Omit<ClientWireRequest, "op">): Promise<void> {
  for (let attempt = 1; ; attempt += 1) {
    const resp = await callClientWireProtobuf({ op: ClientWireOp.UploadVoiceChunk, ...chunk });
    if (resp.ok) return;
    if (!resp.is_offline || attempt >= MAX_ATTEMPTS) {
      throw new Error(resp.error_message || "Ошибка загрузки части файла");
    }
    const delayMs = RETRY_BASE_MS * 2 ** (attempt - 1);
    await new Promise((resolve) => window.setTimeout(resolve, delayMs));
  }
}

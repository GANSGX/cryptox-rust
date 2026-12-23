// Страница для разработки: два браузера переписываются через настоящий сервер.
// В сборку мессенджера не входит. Открывать через `pnpm dev`: /dev/e2ee-probe.html
import {
  publishDevice,
  receiveSealed,
  safetyCode,
  type SealedChat,
  type SealedEvent,
  sendSealed,
  startSealedChat,
} from "../src/lib/e2ee/sealedMessaging";
import { callClientWireProtobuf, ClientWireOp } from "../src/lib/protoWire";

const input = (id: string) => document.getElementById(id) as HTMLInputElement;
const log = (line: string) => {
  document.getElementById("log")?.append(`${line}\n`);
};

let me = "";
let chat: SealedChat | null = null;

async function showCode(chatId: Uint8Array) {
  const code = await safetyCode(me, chatId);
  const target = document.getElementById("code");
  if (target) target.textContent = `Код безопасности: ${code}`;
}

async function onEvents(events: SealedEvent[]) {
  for (const event of events) {
    if (event.kind === "message") log(`${event.from}: ${event.plaintext}`);
    if (event.kind === "rejected") log(`отклонено от ${event.from}: ${event.reason}`);
    if (event.kind === "invited") {
      log(`${event.from} открыл чат`);
      await showCode(event.chatId);
    }
  }
}

document.getElementById("login")?.addEventListener("submit", async (ev) => {
  ev.preventDefault();
  const resp = await callClientWireProtobuf({
    op: ClientWireOp.Login,
    caller_username: input("user").value,
    password: input("password").value,
  });
  if (!resp.ok) return log(resp.error_message);
  me = resp.username;
  try {
    await publishDevice(me);
    log(`вошли как ${me}, ключи опубликованы`);
    await receiveSealed(me, onEvents);
  } catch (err) {
    return log(String(err));
  }
  const scheme = location.protocol === "https:" ? "wss" : "ws";
  const socket = new WebSocket(`${scheme}://${location.host}/ws`);
  let queue = Promise.resolve();
  socket.onmessage = () => {
    queue = queue.then(() => receiveSealed(me, onEvents)).catch((err) => log(String(err)));
  };
});

document.getElementById("send")?.addEventListener("submit", async (ev) => {
  ev.preventDefault();
  try {
    if (!chat) {
      chat = await startSealedChat(me, input("peer").value);
      await showCode(chat.chatId);
    }
    await sendSealed(me, chat, input("text").value);
    log(`вы: ${input("text").value}`);
  } catch (err) {
    log(String(err));
  }
});

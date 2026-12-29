import type { Page, Route } from "@playwright/test";
import { decodeClientWireResponse } from "../../src/lib/proto/wireCodec";
import { encodeMessage } from "../../src/lib/proto/protoTable";
import { RESPONSE_SCHEMA } from "../../src/lib/proto/wireSchema";
import {
  ClientWireOp,
  type ClientWireOpCode,
  type ClientWireResponse,
} from "../../src/lib/proto/wireTypes";

const WIRE = "**/rpc/v1/client-wire";

/** Номер операции лежит в начале запроса: это первое поле записи Protobuf. */
const opOf = (route: Route) => {
  const [tag, op] = route.request().postDataBuffer() ?? [];
  return tag === 8 ? op : undefined;
};

/** Сервер выполнит следующую такую операцию, но его ответ до приложения не дойдёт. */
export async function loseReply(page: Page, op: ClientWireOpCode): Promise<void> {
  let isLost = false;
  await page.route(WIRE, async (route) => {
    if (isLost || opOf(route) !== op) return route.fallback();
    isLost = true;
    await route.fetch();
    await route.abort();
  });
}

/** Такие операции не доходят до сервера, пока не вызвана возвращённая функция. */
export async function breakRequests(page: Page, op: ClientWireOpCode): Promise<() => Promise<void>> {
  const handler = (route: Route) => (opOf(route) === op ? route.abort() : route.fallback());
  await page.route(WIRE, handler);
  return () => page.unroute(WIRE, handler);
}

/** Первая такая операция ждёт на пути к серверу, пока не вызвана возвращённая функция. */
export async function holdRequest(page: Page, op: ClientWireOpCode): Promise<() => void> {
  let release = () => {};
  const released = new Promise<void>((resolve) => (release = resolve));
  let isHeld = false;
  await page.route(WIRE, async (route) => {
    if (!isHeld && opOf(route) === op) {
      isHeld = true;
      await released;
    }
    return route.fallback();
  });
  return release;
}

/** Взломанный сервер: журнал ключей в ответах подделан. Возвращённая функция прекращает обман. */
export async function forgeKeyLog(page: Page): Promise<() => Promise<void>> {
  const handler = async (route: Route) => {
    if (opOf(route) !== ClientWireOp.FetchKeyLog) return route.fallback();
    const response = await route.fetch();
    const body = await response.body();
    const log = Buffer.from(decodeClientWireResponse(new Uint8Array(body)).key_log);
    // Меняется один бит в подписанном заголовке, остальное настоящее
    body[body.indexOf(log) + 40] ^= 1;
    return route.fulfill({ response, body });
  };
  await page.route(WIRE, handler);
  return () => page.unroute(WIRE, handler);
}

/** Меняет ответы сервера на такую операцию. */
export async function changeReplies(
  page: Page,
  op: ClientWireOpCode,
  change: (reply: ClientWireResponse) => void,
): Promise<void> {
  await page.route(WIRE, async (route) => {
    if (opOf(route) !== op) return route.fallback();
    const response = await route.fetch();
    const reply = decodeClientWireResponse(new Uint8Array(await response.body()));
    change(reply);
    return route.fulfill({ response, body: Buffer.from(encodeMessage(RESPONSE_SCHEMA, reply)) });
  });
}

// Наблюдение за мессенджером сценариев, без хранилищ.
import path from "node:path";
import { launch } from "./program.mjs";

const [port, internalPort, publicPort, adminPort] = process.argv.slice(2);
launch("cryptox_watch", (data) => ({
  CRYPTOX_STATUS_BIND: `127.0.0.1:${publicPort}`,
  CRYPTOX_WATCH_BIND: `127.0.0.1:${adminPort}`,
  CRYPTOX_WATCH_URL: `http://127.0.0.1:${port}`,
  CRYPTOX_WATCH_ADMIN_URL: `http://127.0.0.1:${internalPort}`,
  CRYPTOX_WATCH_DB: path.join(data, "watch.redb"),
  CRYPTOX_CHECKS_FILE: path.join(data, "none.json"),
}));

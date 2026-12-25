// Мессенджер для сценариев.
import path from "node:path";
import { launch } from "./program.mjs";

const [port, internalPort] = process.argv.slice(2);
launch(
  "cryptox_server",
  (data) => ({
    CRYPTOX_BIND: `127.0.0.1:${port}`,
    CRYPTOX_ADMIN_BIND: `127.0.0.1:${internalPort}`,
    CRYPTOX_DB_PATH: path.join(data, "e2e.redb"),
    // Все люди сценариев приходят с одного адреса
    CRYPTOX_REGISTRATIONS_PER_HOUR: "10000",
    CRYPTOX_AUTH_ATTEMPTS_PER_MINUTE: "10000",
  }),
  process.env.CRYPTOX_E2E_SERVER,
);

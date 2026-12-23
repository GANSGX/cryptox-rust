// Собирает крейт cryptox-e2ee-wasm. Обертка кладется в src/lib/e2ee/pkg, сам модуль отдает сервер.
import { execFileSync } from "node:child_process";
import { copyFileSync, existsSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../../..");
const target = path.join(root, "target/wasm32-unknown-unknown/wasm/cryptox_e2ee_wasm.wasm");
const pkg = path.join(root, "apps/web/src/lib/e2ee/pkg");
const localTool = path.join(root, "target/tools/bin/wasm-bindgen");
const bindgen = existsSync(localTool) || existsSync(`${localTool}.exe`) ? localTool : "wasm-bindgen";
const run = (cmd, args) => execFileSync(cmd, args, { cwd: root, stdio: "inherit" });

run("cargo", [
  "build", "--profile", "wasm", "--locked", "-p", "cryptox-e2ee-wasm", "--target", "wasm32-unknown-unknown",
]);
run(bindgen, [
  "--target", "web", "--omit-default-module-path", "--remove-name-section", "--remove-producers-section",
  "--out-dir", pkg, target,
]);
copyFileSync(
  path.join(pkg, "cryptox_e2ee_wasm_bg.wasm"),
  path.join(root, "services/edge-gateway/src/e2ee.wasm"),
);

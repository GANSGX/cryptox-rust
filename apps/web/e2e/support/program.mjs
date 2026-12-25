// Запускает собранную программу с пустой временной папкой, которая после неё удаляется.
import { spawn } from "node:child_process";
import { existsSync, mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";

const suffix = process.platform === "win32" ? ".exe" : "";

/** `settings` получает временную папку и отдаёт переменные окружения. */
export function launch(name, settings, binary = path.resolve(import.meta.dirname, `../../../../target/release/${name}${suffix}`)) {
  if (!existsSync(binary)) {
    console.error(`Нет программы ${binary}. Соберите её: cargo build --release --bin ${name}`);
    process.exit(1);
  }
  const data = mkdtempSync(path.join(tmpdir(), "cryptox-e2e-"));
  const program = spawn(binary, { stdio: "inherit", env: { ...process.env, ...settings(data) } });
  const stop = () => program.kill();
  process.on("SIGINT", stop);
  process.on("SIGTERM", stop);
  program.on("exit", (code) => {
    rmSync(data, { recursive: true, force: true, maxRetries: 5 });
    process.exit(code ?? 0);
  });
}

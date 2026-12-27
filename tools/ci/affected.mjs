// Решает по изменённым файлам, что проверять. Этим пользуются и GitHub, и `just check`.
import { execFileSync } from "node:child_process";
import { appendFileSync, existsSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const root = path.resolve(import.meta.dirname, "../..");

/**
 * - server: тесты сервера и покрытие
 * - windows: они же в Windows
 * - app: сборка, сценарии в браузере и покрытие приложения
 * - unit: типы и обычные тесты приложения, входят и в app
 * - libraries: известные уязвимости библиотек
 */
export const EVERYTHING = ["server", "windows", "app", "unit", "libraries"];

/** Подходит первое правило. Файл без правила запускает всё: лишняя проверка лучше пропущенной. */
const RULES = [
  [/^(docs|\.agents|ops)\/|\.md$|^THIRD-PARTY-NOTICES\.txt$/, []],
  [/^\.github\/(CODEOWNERS|dependabot\.yml|workflows\/(deep-checks|cache-cleanup)\.yml)$/, []],
  [/^\.cargo\/mutants\.toml$/, []],
  [/^\.cargo\/audit\.toml$/, ["libraries"]],
  // Сами тесты в программы не попадают, поэтому на сценарии в браузере не влияют
  [/^(crates|services)\/[^/]+\/(src\/)?tests\/|^tools\/key-log-auditor\//, ["server", "windows"]],
  // Собранные страницы одинаковы для всех систем
  [/^services\/[^/]+\/src\/[^/]+\.(html|wasm)$/, ["server", "app", "unit"]],
  [/^(crates|services)\/[^/]+\/Cargo\.toml$/, EVERYTHING],
  [/^(crates|services)\//, ["server", "windows", "app", "unit"]],
  [/^apps\/web\/(package\.json|pnpm-lock\.yaml)$/, ["app", "unit", "libraries"]],
  [/^apps\/web\//, ["app", "unit"]],
  [/^tools\/dev\/|^justfile$/, ["unit"]],
];

export function areasFor(files) {
  const found = new Set(files.flatMap((file) => RULES.find(([pattern]) => pattern.test(file))?.[1] ?? EVERYTHING));
  return EVERYTHING.filter((area) => found.has(area));
}

/** Полный путь: по одному имени Windows запустила бы и git.exe, подложенный в папку проекта. */
function findGit() {
  const name = process.platform === "win32" ? "git.exe" : "git";
  const folders = (process.env.PATH ?? "").split(path.delimiter).filter((folder) => path.isAbsolute(folder));
  const found = folders.map((folder) => path.join(folder, name)).find((file) => existsSync(file));
  if (!found) throw new Error("Не найден git");
  return found;
}

const git = (...args) => execFileSync(findGit(), args, { cwd: root, encoding: "utf8", maxBuffer: 64 * 1024 * 1024 });
/** Переименованный файл виден под обоими именами: он мог уйти из проверяемой папки. */
const changed = (...range) => git("diff", "--name-only", "--no-renames", "-z", ...range).split("\0").filter(Boolean);

/** Всё, чего ещё нет в main, вместе с незакоммиченным. */
export function localAreas() {
  try {
    const base = git("merge-base", "origin/main", "HEAD").trim();
    const added = git("ls-files", "--others", "--exclude-standard", "-z").split("\0").filter(Boolean);
    return areasFor([...changed(base), ...added]);
  } catch {
    return EVERYTHING;
  }
}

/** Ночью проверяется всё, если за сутки что-то менялось. Запас нужен: GitHub запускает с опозданием на часы. */
const wasQuiet = () => git("log", "--since=36 hours ago", "--format=%h").trim() === "";

export function areasOnGitHub({ event, base }, read = changed, isQuiet = wasQuiet) {
  if (event === "schedule") return isQuiet() ? ["libraries"] : EVERYTHING;
  if (event !== "pull_request" && event !== "push") return EVERYTHING;
  try {
    return areasFor(read(base, "HEAD"));
  } catch {
    // Прежнего состояния нет, например ветку создали заново
    return EVERYTHING;
  }
}

/** Ответ для GitHub: на каких системах проверять сервер и нужны ли остальные проверки. */
export function outputsFor(areas) {
  const systems = [areas.includes("server") && "ubuntu-latest", areas.includes("windows") && "windows-latest"];
  return {
    server: JSON.stringify(systems.filter(Boolean)),
    app: String(areas.includes("app")),
    unit: String(areas.includes("unit")),
    libraries: String(areas.includes("libraries")),
  };
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const areas = areasOnGitHub({ event: process.env.EVENT, base: process.env.BASE });
  const lines = Object.entries(outputsFor(areas)).map(([name, value]) => `${name}=${value}\n`);
  appendFileSync(process.env.GITHUB_OUTPUT, lines.join(""));
  appendFileSync(process.env.GITHUB_STEP_SUMMARY, `Проверяется: ${areas.join(", ") || "ничего, менялись только документы"}\n`);
}

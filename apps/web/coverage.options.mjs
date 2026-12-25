import path from "node:path";

const root = import.meta.dirname.replaceAll("\\", "/");

/** Один и тот же файл приходит и с диска, и со страницы: путь у него должен быть общий. */
function sourcePath(filePath) {
  const clean = filePath.replaceAll("\\", "/").split("?")[0];
  const start = clean.lastIndexOf("src/");
  return start === -1 ? clean : clean.slice(start);
}

/** Свой код: без сгенерированной обёртки над Rust и описаний типов. */
const isOwn = (file) =>
  /(^|\/)src\/.+\.tsx?$/.test(file) && !file.includes("/e2ee/pkg/") && !file.endsWith(".d.ts");

/** @type {import("monocart-coverage-reports").CoverageReportOptions} */
export const inspect = {
  name: "CryptoX web",
  logging: "error",
  entryFilter: (entry) => isOwn(entry.url.split("?")[0]),
  sourceFilter: (file) => isOwn(sourcePath(file)),
  sourcePath,
};

export const outputDir = (name) => path.join(root, "coverage", name);

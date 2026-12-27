// Единственная обязательная проверка перед слиянием. Остальные запускаются не всегда, и пропуск
// GitHub считает успехом, даже если проверку пропустили из-за поломки перед ней.
import { fileURLToPath } from "node:url";

/** Какая проверка обязана была пройти при таком ответе affected.mjs. Нет ответа: обязаны все. */
const EXPECTED = {
  server: ({ server }) => server !== "[]",
  app: ({ app, unit }) => app !== "false" || unit !== "false",
  scenarios: ({ app }) => app !== "false",
  coverage: ({ app }) => app !== "false",
  vulnerabilities: ({ libraries }) => libraries !== "false",
};

/** Что не так. Пустой список: можно вливать. `needs` приходит от GitHub. */
export function problems(needs) {
  if (needs.changes?.result !== "success") return ["changes: не удалось понять, что проверять"];
  const outputs = needs.changes.outputs ?? {};
  return Object.entries(EXPECTED).flatMap(([job, isExpected]) => {
    const result = needs[job]?.result ?? "missing";
    const isFine = result === "success" || (result === "skipped" && !isExpected(outputs));
    return isFine ? [] : [`${job}: ${result}`];
  });
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const found = problems(JSON.parse(process.env.NEEDS));
  console.log(found.join("\n") || "Всё нужное проверено");
  if (found.length > 0) process.exit(1);
}

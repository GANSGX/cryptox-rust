import path from "path";
import { defineConfig } from "vitest/config";
import { inspect, outputDir } from "./coverage.options.mjs";

export default defineConfig({
  resolve: { alias: { "@": path.resolve(__dirname, "./src") } },
  test: {
    include: ["tests/**/*.test.{mjs,ts,tsx}"],
    setupFiles: ["tests/setup.ts"],
    coverage: {
      provider: "custom",
      customProviderModule: "vitest-monocart-coverage",
      include: ["src/**/*.{ts,tsx}"],
      // Итог считается вместе со сценариями в браузере: scripts/coverage.mjs
      coverageReportOptions: { ...inspect, outputDir: outputDir("unit"), reports: ["raw"] },
    } as never,
  },
});

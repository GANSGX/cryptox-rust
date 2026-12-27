import path from "path";
import tailwindcss from "@tailwindcss/vite";
import react from "@vitejs/plugin-react";
import { defineConfig } from "vite";
import { viteSingleFile } from "vite-plugin-singlefile";

/** Программа наблюдения: страницы статуса и дашборда. */
const watcher = process.env.CRYPTOX_DEV_WATCHER ?? "http://127.0.0.1:9091";

/** Каждая страница собирается в свой файл: status и dashboard встроены в программу наблюдения. */
const page = process.env.CRYPTOX_PAGE ?? "index";

/** Сервер CryptoX для `pnpm dev`. */
const backend = process.env.CRYPTOX_DEV_SERVER ?? "http://127.0.0.1:8080";

/** При замере покрытия правка любого файла перезагружала бы страницу посреди сценария. */
const isMeasuring = Boolean(process.env.CRYPTOX_COVERAGE);

export default defineConfig({
  plugins: [react(), tailwindcss(), viteSingleFile()],
  resolve: {
    alias: {
      "@": path.resolve(__dirname, "./src"),
    },
  },
  server: {
    watch: isMeasuring ? null : undefined,
    proxy: {
      // Хост не подменяется: по нему сервер отличает свою страницу от чужого сайта
      "/rpc": { target: backend, changeOrigin: false },
      "^/api/(status|overview|errors|journal|chart|trace)": { target: watcher },
      "/api": { target: backend, changeOrigin: false },
      "/e2ee.wasm": { target: backend, changeOrigin: false },
      "/ws": { target: backend, changeOrigin: false, ws: true },
    },
  },
  build: {
    outDir: `dist/${page}`,
    emptyOutDir: true,
    rollupOptions: {
      input: `${page}.html`,
      // Из pdf-lib нужен только разбор файла: без этого в страницу попадают и шрифты
      treeshake: { moduleSideEffects: (id) => !/[\\/]@?pdf-lib[\\/]/.test(id) },
    },
  },
});

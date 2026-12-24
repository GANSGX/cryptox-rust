// Загружает модули приложения в Node так же, как их собирает Vite.
import { createServer } from "vite";

export async function loadModules() {
  globalThis.window = globalThis;
  const vite = await createServer({
    configFile: false,
    logLevel: "error",
    optimizeDeps: { noDiscovery: true },
    server: { middlewareMode: true, ws: false, watch: null },
  });
  return { load: (file) => vite.ssrLoadModule(`/src/${file}`), close: () => vite.close() };
}

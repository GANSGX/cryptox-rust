import { test as base, type BrowserContext, type Page } from "@playwright/test";
import { e2eReport } from "./coverageReport";

export { expect } from "@playwright/test";

const INLINE_MAP = /\/\/# sourceMappingURL=data:application\/json;base64,([\w+/=]+)\s*$/;

/** Vite пишет в карте только имя файла, а одинаковые имена бывают в разных папках. */
function withFullPath<T extends { url: string; source?: string }>(entry: T) {
  const encoded = entry.source?.match(INLINE_MAP)?.[1];
  if (!encoded) return entry;
  const sourceMap = JSON.parse(Buffer.from(encoded, "base64").toString()) as object;
  const file = new URL(entry.url).pathname.slice(1);
  return { ...entry, sourceMap: { ...sourceMap, sources: [file] } };
}

/** Чужие библиотеки составляют почти весь объём, а в отчёт не входят: отсекаются сразу. */
const isOwn = ({ url }: { url: string }) => new URL(url).pathname.startsWith("/src/");

async function collect(pages: Page[]): Promise<void> {
  const entries = await Promise.all(pages.map((page) => page.coverage.stopJSCoverage()));
  const used = entries.flat().filter(isOwn).map(withFullPath);
  if (used.length > 0) await e2eReport().add(used);
}

const measure = (page: Page) => page.coverage.startJSCoverage({ resetOnNavigation: false });

/** Со старой страницей браузер забывает и её счётчики, поэтому они снимаются до перехода. */
async function watch(page: Page): Promise<void> {
  const [goto, reload] = [page.goto.bind(page), page.reload.bind(page)];
  const save = async () => {
    await collect([page]);
    await measure(page);
  };
  page.goto = async (...args) => {
    await save();
    return goto(...args);
  };
  page.reload = async (...args) => {
    await save();
    return reload(...args);
  };
  await measure(page);
}

/** Окно, в котором записывается, какие строки приложения выполнились. */
function measured(context: BrowserContext): BrowserContext {
  const [newPage, close] = [context.newPage.bind(context), context.close.bind(context)];
  context.newPage = async () => {
    const page = await newPage();
    await watch(page);
    return page;
  };
  context.close = async (reason) => {
    await collect(context.pages());
    await close(reason);
  };
  return context;
}

/** Закрывает за сценарием все его окна. Сам Playwright этого не делает, и к тридцатому кончается память. */
export const test = base.extend<{ tidy: undefined }>({
  tidy: [
    async ({ browser }, use) => {
      const open = new Set<BrowserContext>();
      const newContext = browser.newContext.bind(browser);
      browser.newContext = async (options) => {
        const context = await newContext(options);
        open.add(context);
        context.on("close", () => open.delete(context));
        return process.env.CRYPTOX_COVERAGE ? measured(context) : context;
      };
      await use(undefined);
      await Promise.all([...open].map((context) => context.close()));
      browser.newContext = newContext;
    },
    { auto: true },
  ],
});

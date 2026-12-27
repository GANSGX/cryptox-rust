import type { Page } from "@playwright/test";

/** Светлый текст на светлом фоне: так выглядит забытая в коде вторая тема. */
export const paleText = (page: Page) =>
  page.evaluate(() =>
    [...document.querySelectorAll<HTMLElement>("h1, h2, h3, p, span, label, input, button")]
      .filter((el) => el.offsetParent && [...el.childNodes].some((n) => n.nodeType === 3 && n.textContent?.trim()))
      .filter((el) => {
        const canvas = document.createElement("canvas").getContext("2d", { willReadFrequently: true })!;
        const lightness = (color: string) => {
          canvas.clearRect(0, 0, 1, 1);
          canvas.fillStyle = color;
          canvas.fillRect(0, 0, 1, 1);
          const [r, g, b, a] = canvas.getImageData(0, 0, 1, 1).data;
          return a < 128 ? undefined : (r + g + b) / 765;
        };
        let behind: number | undefined;
        for (let at: HTMLElement | null = el; at && behind === undefined; at = at.parentElement) {
          if (getComputedStyle(at).backgroundImage !== "none") return false;
          behind = lightness(getComputedStyle(at).backgroundColor);
        }
        const text = lightness(getComputedStyle(el).color) ?? 1;
        return Math.abs(text - (behind ?? 1)) < 0.2;
      })
      .map((el) => el.textContent),
  );

import type { CSSProperties } from "react";

/** Цвет штрихов меняется вместе с темой через переменную, без перерисовки рисунка. */
export const strokeStyle: CSSProperties = { stroke: "var(--tg-doodle-stroke)" };
export const fillStyle: CSSProperties = { fill: "var(--tg-doodle-stroke)", stroke: "none" };

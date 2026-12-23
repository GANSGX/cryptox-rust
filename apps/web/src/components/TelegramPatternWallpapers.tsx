import React from "react";
import { DoodleTileLower } from "./DoodleTileLower";
import { DoodleTileUpper } from "./DoodleTileUpper";
import { strokeStyle } from "./doodleStyles";

/**
 * Плотный бесшовный статичный SVG-паттерн в стиле оригинального Telegram Web.
 * Мемоизирован (`React.memo`) и переключает градиент штрихов через CSS-переменную
 * `--tg-doodle-stroke` за 0 мс без перерисовки SVG DOM во время View Transition волны.
 */
export const TelegramPatternWallpapers: React.FC = React.memo(
  () => {
    return (
      <div
        className="pointer-events-none fixed inset-0 z-0 overflow-hidden select-none"
        aria-hidden="true"
      >
        <svg
          className="h-full w-full"
          xmlns="http://www.w3.org/2000/svg"
          width="100%"
          height="100%"
        >
          <defs>
            {/* Градиент для тёмной темы */}
            <linearGradient
              id="tg-doodle-stroke-dark"
              x1="0%"
              y1="0%"
              x2="100%"
              y2="100%"
            >
              <stop offset="0%" stopColor="#9370db" stopOpacity="0.24" />
              <stop offset="30%" stopColor="#c084fc" stopOpacity="0.21" />
              <stop offset="65%" stopColor="#f472b6" stopOpacity="0.20" />
              <stop offset="100%" stopColor="#fb923c" stopOpacity="0.22" />
            </linearGradient>

            {/* Градиент для светлой темы */}
            <linearGradient
              id="tg-doodle-stroke-light"
              x1="0%"
              y1="0%"
              x2="100%"
              y2="100%"
            >
              <stop offset="0%" stopColor="#4f46e5" stopOpacity="0.18" />
              <stop offset="35%" stopColor="#7c3aed" stopOpacity="0.16" />
              <stop offset="70%" stopColor="#db2777" stopOpacity="0.15" />
              <stop offset="100%" stopColor="#2563eb" stopOpacity="0.18" />
            </linearGradient>

            {/* Единый высокоплотный бесшовный тайл 380x380: Космос + Астрономия + Математика + Физика */}
            <pattern
              id="pattern-science-cosmos-dense"
              x="0"
              y="0"
              width="380"
              height="380"
              patternUnits="userSpaceOnUse"
            >
              <g
                style={strokeStyle}
                fill="none"
                strokeWidth="1.45"
                strokeLinecap="round"
                strokeLinejoin="round"
              >
                <DoodleTileUpper />
                <DoodleTileLower />
              </g>
            </pattern>
          </defs>

          <rect
            x="0"
            y="0"
            width="100%"
            height="100%"
            fill="url(#pattern-science-cosmos-dense)"
          />
        </svg>
      </div>
    );
  }
);

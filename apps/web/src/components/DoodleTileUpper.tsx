import React from "react";
import { fillStyle } from "./doodleStyles";

/** Верхняя половина рисунков фона. */
export const DoodleTileUpper: React.FC = () => (
  <>
      {/* 1. Сатурн с кольцами и орбитальным спутником */}
      <g transform="translate(38, 42) rotate(-18)">
        <circle cx="0" cy="0" r="16" />
        <path d="M-9 -6 Q0 -2 9 -6" />
        <path d="M-12 4 Q0 8 12 4" />
        <ellipse cx="0" cy="0" rx="32" ry="9" />
        <ellipse cx="0" cy="0" rx="26" ry="6" />
        <circle cx="35" cy="-6" r="2.2" />
      </g>

      {/* 2. Формула Эйлера и крипто-интеграл Контура */}
      <g transform="translate(105, 30) rotate(-6)">
        <path d="M0 22 C0 8 8 0 14 4 C16 6 14 10 11 9" />
        <ellipse cx="3.5" cy="11" rx="4.5" ry="2.8" />
        <text
          x="13"
          y="15"
          fontFamily="JetBrains Mono, monospace"
          fontSize="11.5"
          fontWeight="600"
          style={fillStyle}
        >
          e^(iπ)+1=0
        </text>
      </g>

      {/* 3. Атом Резерфорда-Бора с 3 электронными орбиталями */}
      <g transform="translate(245, 42) rotate(12)">
        <circle cx="0" cy="0" r="3.5" style={fillStyle} />
        <ellipse cx="0" cy="0" rx="22" ry="8" />
        <ellipse cx="0" cy="0" rx="22" ry="8" transform="rotate(60)" />
        <ellipse cx="0" cy="0" rx="22" ry="8" transform="rotate(120)" />
        <circle cx="22" cy="0" r="2" />
        <circle cx="-11" cy="19" r="2" />
        <circle cx="-11" cy="-19" r="2" />
      </g>

      {/* 4. Космическая ракета на взлёте */}
      <g transform="translate(332, 48) rotate(32)">
        <path d="M0 -24 C10 -12 11 5 11 16 L-11 16 C-11 5 -10 -12 0 -24 Z" />
        <path d="M-7 -12 Q0 -9 7 -12" />
        <circle cx="0" cy="-2" r="4.5" />
        <circle cx="0" cy="7" r="2.2" />
        <path d="M-11 8 L-19 19 L-11 16" />
        <path d="M11 8 L19 19 L11 16" />
        <path d="M-5 16 Q0 28 5 16" />
        <path d="M-2.5 16 Q0 23 2.5 16" />
      </g>

      {/* 5. Оптическая призма Ньютона с дисперсией луча */}
      <g transform="translate(158, 86) rotate(-8)">
        <polygon points="0,-18 -20,15 20,15" />
        <line x1="-34" y1="4" x2="-9" y2="-2" />
        <line x1="9" y1="-4" x2="34" y2="-12" />
        <line x1="11" y1="0" x2="36" y2="-4" />
        <line x1="13" y1="4" x2="36" y2="4" />
        <line x1="15" y1="8" x2="34" y2="12" />
      </g>

      {/* 6. Астрономический телескоп на треноге */}
      <g transform="translate(46, 128) rotate(14)">
        <path d="M-20 -10 L18 -20 L22 -10 L-16 -2 Z" />
        <path d="M18 -22 L25 -24 L28 -10 L22 -8 Z" />
        <path d="M-20 -10 L-26 -8 L-24 -1 L-17 -3" />
        <circle cx="0" cy="-6" r="3" />
        <line x1="0" y1="-3" x2="-15" y2="20" />
        <line x1="0" y1="-3" x2="15" y2="20" />
        <line x1="0" y1="-3" x2="0" y2="22" />
      </g>

      {/* 7. 3D Изометрический тессеракт / гиперкуб */}
      <g transform="translate(108, 122) rotate(16)">
        <polygon points="0,-18 16,-9 16,9 0,18 -16,9 -16,-9" />
        <polyline points="-16,-9 0,0 16,-9" />
        <line x1="0" y1="0" x2="0" y2="18" />
        <polygon
          points="0,-9 8,-4.5 8,4.5 0,9 -8,4.5 -8,-4.5"
          strokeDasharray="2 2"
        />
      </g>

      {/* 8. Шлем космонавта с бликом и антенной */}
      <g transform="translate(226, 122) rotate(-12)">
        <circle cx="0" cy="0" r="18" />
        <rect x="-12" y="-9" width="24" height="15" rx="7.5" />
        <path d="M-7 -5 Q-2 -7 4 -5" />
        <path d="M-11 16 L11 16 L14 21 L-14 21 Z" />
        <line x1="18" y1="-4" x2="23" y2="-15" />
        <circle cx="23" cy="-17" r="2" />
      </g>

      {/* 9. Уравнение Шрёдингера и волновая функция Ψ */}
      <g transform="translate(292, 114) rotate(7)">
        <text
          x="0"
          y="12"
          fontFamily="JetBrains Mono, monospace"
          fontSize="11.5"
          fontWeight="600"
          style={fillStyle}
        >
          iℏ∂Ψ/∂t = ĤΨ
        </text>
        <path d="M2 20 Q12 10 22 20 T42 20 T62 20 T82 20" />
      </g>

      {/* 10. Орбитальный спутник с солнечными батареями */}
      <g transform="translate(164, 174) rotate(-26)">
        <rect x="-6" y="-9" width="12" height="18" rx="2.5" />
        <rect x="-28" y="-6" width="18" height="12" rx="1.5" />
        <rect x="10" y="-6" width="18" height="12" rx="1.5" />
        <line x1="-19" y1="-6" x2="-19" y2="6" />
        <line x1="19" y1="-6" x2="19" y2="6" />
        <line x1="-28" y1="0" x2="-10" y2="0" />
        <line x1="10" y1="0" x2="28" y2="0" />
        <path d="M-6 9 Q0 16 6 9" />
        <line x1="0" y1="13" x2="0" y2="21" />
        <circle cx="0" cy="23" r="2" />
      </g>

      {/* 11. Золотая спираль Фибоначчи и сетка */}
      <g transform="translate(36, 218) rotate(-8)">
        <rect x="-18" y="-12" width="36" height="24" rx="1.5" />
        <line x1="6" y1="-12" x2="6" y2="12" />
        <line x1="6" y1="0" x2="18" y2="0" />
        <path d="M-18 12 A24 24 0 0 1 6 -12 A12 12 0 0 1 18 0 A6 6 0 0 1 12 6 A3 3 0 0 1 9 3" />
      </g>

      {/* 12. Эллиптическая кривая Cryptography y² = x³ + ax + b */}
      <g transform="translate(94, 212) rotate(5)">
        <line x1="-18" y1="0" x2="24" y2="0" strokeDasharray="2 2" />
        <line x1="0" y1="-18" x2="0" y2="18" strokeDasharray="2 2" />
        <path d="M16 -16 C2 -12 -14 0 2 0 C14 0 2 -12 -10 0 C2 12 14 0 2 0 C-14 0 2 12 16 16" />
      </g>
  </>
);

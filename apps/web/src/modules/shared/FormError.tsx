import React from "react";
import { cn } from "../../lib/utils";

/** Ошибка под формой. */
export const FormError: React.FC<{ isDark: boolean; text: string }> = ({ isDark, text }) =>
  text ? (
    <p role="alert" className={cn("text-[13px]", isDark ? "text-rose-400" : "text-rose-600")}>
      {text}
    </p>
  ) : null;

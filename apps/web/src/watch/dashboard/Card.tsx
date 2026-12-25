import { CircleHelp } from "lucide-react";
import type { ReactNode } from "react";
import { useState } from "react";
import type { Loaded } from "../api";

interface CardProps {
  title: string;
  /** Что здесь показано и когда пора беспокоиться. */
  help: string;
  actions?: ReactNode;
  children: ReactNode;
}

export function Card({ title, help, actions, children }: CardProps) {
  const [isHelpOpen, setHelpOpen] = useState(false);
  return (
    <section aria-label={title} className="flex min-w-0 flex-col rounded-2xl border border-line bg-card p-4">
      <div className="mb-3 flex items-center gap-2">
        <h2 className="text-sm font-semibold">{title}</h2>
        <button
          type="button"
          aria-label={`Что такое «${title}»`}
          aria-expanded={isHelpOpen}
          className="text-ink-soft hover:text-ink"
          onClick={() => setHelpOpen((last) => !last)}
        >
          <CircleHelp size={14} aria-hidden />
        </button>
        <div className="ml-auto flex items-center gap-1">{actions}</div>
      </div>
      {isHelpOpen && <p className="mb-3 rounded-lg bg-soft px-3 py-2 text-xs text-ink-soft">{help}</p>}
      {children}
    </section>
  );
}

interface AnswerProps<T> {
  loaded: Loaded<T[]>;
  empty: string;
  children: (rows: T[]) => ReactNode;
}

/** Загрузка, ошибка и пустой список везде выглядят одинаково. */
export function Answer<T>({ loaded: { data, error }, empty, children }: AnswerProps<T>) {
  const isEmpty = data?.length === 0;
  return (
    <>
      {error && <p className="rounded-lg bg-soft px-3 py-2 text-xs text-ink-soft">{error}</p>}
      {!error && (!data || isEmpty) && <p className="text-sm text-ink-soft">{data ? empty : "Загрузка…"}</p>}
      {data && !isEmpty && children(data)}
    </>
  );
}

interface RowButtonProps {
  onClick: () => void;
  children: ReactNode;
}

export function RowButton({ onClick, children }: RowButtonProps) {
  return (
    <button
      type="button"
      className="flex w-full items-center gap-3 border-t border-line py-2 text-left text-sm first:border-t-0 hover:bg-soft"
      onClick={onClick}
    >
      {children}
    </button>
  );
}

interface ChoiceProps<T extends string | number> {
  label: string;
  options: readonly (readonly [T, string])[];
  value: T;
  onChange: (value: T) => void;
}

export function Choice<T extends string | number>({ label, options, value, onChange }: ChoiceProps<T>) {
  return (
    <div role="group" aria-label={label} className="flex rounded-lg bg-soft p-0.5 text-xs">
      {options.map(([option, title]) => (
        <button
          key={option}
          type="button"
          aria-pressed={option === value}
          className="rounded-md px-2 py-1 text-ink-soft aria-pressed:bg-card aria-pressed:text-ink"
          onClick={() => onChange(option)}
        >
          {title}
        </button>
      ))}
    </div>
  );
}

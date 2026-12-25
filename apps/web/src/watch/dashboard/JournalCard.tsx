import { useDeferredValue, useState } from "react";
import type { JournalLine } from "../api";
import { useLoaded } from "../api";
import { formatDay, formatExactClock } from "../format";
import { Answer, Card, Choice } from "./Card";

const REFRESH_MS = 15_000;
const FIRST_LINES = 100;
const LEVELS = [
  ["all", "всё"],
  ["errors", "только ошибки"],
] as const;

export const LEVEL_LOOKS: Record<string, [label: string, color: string]> = {
  error: ["ошибка", "bg-critical"],
  warn: ["внимание", "bg-warning"],
  info: ["событие", "bg-nothing"],
};

export function LevelMark({ level }: { level: string }) {
  const [label, color] = LEVEL_LOOKS[level] ?? [level, "bg-nothing"];
  return (
    <span className="inline-flex w-20 shrink-0 items-center gap-1.5 text-xs text-ink-soft">
      <span className={`size-2 rounded-full ${color}`} />
      {label}
    </span>
  );
}

interface JournalCardProps {
  hours: number;
  onOpen: (line: JournalLine) => void;
}

/** Подробный журнал сервера с поиском. */
export function JournalCard({ hours, onOpen }: JournalCardProps) {
  const [level, setLevel] = useState<"all" | "errors">("all");
  const [text, setText] = useState("");
  const [isWhole, setWhole] = useState(false);
  const query = new URLSearchParams({ hours: String(hours), level, text: useDeferredValue(text.trim()) });
  const loaded = useLoaded<JournalLine[]>(`/api/journal?${query}`, REFRESH_MS);
  return (
    <Card
      title="Журнал"
      help="Всё, о чём сообщил сервер. Имён, текстов и ключей здесь нет. Нажмите на строку, чтобы увидеть причину и путь запроса."
      actions={<Choice label="Что показывать" options={LEVELS} value={level} onChange={setLevel} />}
    >
      <input
        type="search"
        value={text}
        aria-label="Поиск по журналу"
        placeholder="Поиск по журналу"
        className="mb-2 rounded-lg border border-line bg-page px-3 py-2 text-sm"
        onChange={(event) => setText(event.target.value)}
      />
      <Answer loaded={loaded} empty="Записей нет.">
        {(lines) => (
          <>
            <ul>
              {(isWhole ? lines : lines.slice(0, FIRST_LINES)).map((line, idx) => (
                <li key={`${line.at_ms}-${line.place}-${idx}`} className="border-t border-line">
                  <button
                    type="button"
                    className="flex w-full flex-wrap items-baseline gap-x-3 py-1.5 text-left text-sm hover:bg-soft"
                    onClick={() => onOpen(line)}
                  >
                    <time className="text-xs text-ink-soft tabular-nums" title={formatDay(line.at_ms)}>
                      {formatExactClock(line.at_ms)}
                    </time>
                    <LevelMark level={line.level} />
                    <span className="min-w-0 flex-1 basis-60 break-words">
                      {line.text}
                      {line.details && <span className="text-ink-soft">: {line.details}</span>}
                    </span>
                  </button>
                </li>
              ))}
            </ul>
            {!isWhole && lines.length > FIRST_LINES && (
              <button type="button" className="mt-2 text-sm text-series" onClick={() => setWhole(true)}>
                Показать все {lines.length}
              </button>
            )}
          </>
        )}
      </Answer>
    </Card>
  );
}

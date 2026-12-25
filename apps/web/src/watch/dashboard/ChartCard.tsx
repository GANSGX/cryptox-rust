import type { Overview, Series } from "../api";
import { useLoaded } from "../api";
import { formatMs, formatNumber, formatPercent } from "../format";
import { Answer, Card } from "./Card";
import { LineChart } from "./LineChart";

const REFRESH_MS = 30_000;

type Numbers = Overview["latest"]["numbers"];
interface Measure {
  title: string;
  help: string;
  format: (value: number) => string;
  value: (numbers: Numbers) => number | null;
}

export const MEASURES = {
  online: {
    title: "Сейчас в сети",
    help: "Открытые приложения. Резкое падение до нуля значит, что люди потеряли связь с сервером.",
    format: formatNumber,
    value: (numbers) => numbers.online,
  },
  messages: {
    title: "Сообщений в минуту",
    help: "Сколько сообщений сервер принял. Ночью меньше, это нормально. Плохо, если люди в сети есть, а сообщений нет.",
    format: formatNumber,
    value: (numbers) => numbers.messages_per_minute,
  },
  latency: {
    title: "Скорость ответа",
    help: "За столько сервер отвечает на 95 запросов из 100. До 50 мс отлично, дольше секунды человек уже замечает.",
    format: formatMs,
    value: (numbers) => numbers.latency_ms,
  },
  failures: {
    title: "Запросов с ошибкой",
    help: "Доля запросов, с которыми сервер не справился по своей вине. Неверный пароль сюда не входит. Норма: ноль.",
    format: formatPercent,
    value: (numbers) => numbers.failed_percent,
  },
} satisfies Record<string, Measure>;

export type MeasureId = keyof typeof MEASURES;
const IDS = Object.keys(MEASURES) as MeasureId[];

interface TilesProps {
  numbers: Numbers;
  chosen: MeasureId;
  onChoose: (id: MeasureId) => void;
}

/** Главные числа. Нажатие показывает, как число менялось. */
export function Tiles({ numbers, chosen, onChoose }: TilesProps) {
  return (
    <div role="group" aria-label="Главные числа" className="grid grid-cols-2 gap-3 lg:grid-cols-4">
      {IDS.map((id) => {
        const { title, value, format } = MEASURES[id];
        const now = value(numbers);
        return (
          <button
            key={id}
            type="button"
            aria-pressed={id === chosen}
            className="rounded-2xl border border-line bg-card p-4 text-left hover:bg-soft aria-pressed:border-series"
            onClick={() => onChoose(id)}
          >
            <span className="block text-xs text-ink-soft">{title}</span>
            {now === null ? (
              <span className="text-sm leading-8 text-ink-soft">пока не было</span>
            ) : (
              <span className="text-2xl font-semibold">{format(now)}</span>
            )}
          </button>
        );
      })}
    </div>
  );
}

export function ChartCard({ id, hours }: { id: MeasureId; hours: number }) {
  const { title, help, format } = MEASURES[id];
  const loaded = useLoaded<Series[]>(`/api/chart/${id}?hours=${hours}`, REFRESH_MS);
  return (
    <Card title={title} help={help}>
      <Answer loaded={loaded} empty="За это время измерений нет.">
        {([series]) => <LineChart title={title} points={series.points} format={format} />}
      </Answer>
    </Card>
  );
}

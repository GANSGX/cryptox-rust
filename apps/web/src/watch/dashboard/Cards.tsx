import type { Checks, FoundRequest, Overview, RepeatedError, Series, ServiceId } from "../api";
import { useLoaded } from "../api";
import { formatAgo, formatClock, formatMs, formatPercent, plural } from "../format";
import { StateIcon, StateMark } from "../StateMark";
import { Answer, Card, RowButton } from "./Card";
import { operationTitle } from "./names";

const REFRESH_MS = 30_000;
const ROWS = 6;

interface ServicesCardProps {
  overview: Overview;
  onOpen: (service: ServiceId) => void;
}

export function ServicesCard({ overview, onOpen }: ServicesCardProps) {
  const { latest, titles, is_fresh: isFresh } = overview;
  const states = new Map(latest.services);
  return (
    <Card
      title="Сервисы"
      help="Чем пользуются люди. Проверяется каждые 15 секунд. «С перебоями»: сбоит хотя бы каждый двадцатый запрос или каждый пятый идёт дольше секунды. «Не работает»: сбоит половина."
    >
      {titles.map(([id, title]) => (
        <RowButton key={id} onClick={() => onOpen(id)}>
          <span className="flex-1">{title}</span>
          <StateMark state={(isFresh && states.get(id)) || null} />
        </RowButton>
      ))}
    </Card>
  );
}

interface ErrorsCardProps {
  hours: number;
  onOpen: (error: RepeatedError) => void;
}

export function ErrorsCard({ hours, onOpen }: ErrorsCardProps) {
  const loaded = useLoaded<RepeatedError[]>(`/api/errors?hours=${hours}`, REFRESH_MS);
  return (
    <Card
      title="Ошибки"
      help="Одинаковые ошибки собраны в одну строку. «Новая» появилась в последний час. Нажмите, чтобы узнать причину и что делать."
    >
      <Answer loaded={loaded} empty="Ошибок не было.">
        {(errors) =>
          errors.slice(0, ROWS).map((error) => (
            <RowButton key={`${error.place}-${error.text}`} onClick={() => onOpen(error)}>
              <StateIcon state={error.level === "error" ? "down" : "degraded"} />
              <span className="min-w-0 flex-1">
                <span className="block truncate">{error.text}</span>
                <span className="block truncate font-mono text-xs text-ink-soft">{error.place.split("/").slice(-2).join("/")}</span>
              </span>
              <span className="shrink-0 text-xs">
                {error.is_new && <b className="font-semibold">новая, </b>}
                {plural(error.count, "раз", "раза", "раз")}
              </span>
            </RowButton>
          ))
        }
      </Answer>
    </Card>
  );
}

interface SlowCardProps {
  hours: number;
  onOpen: (request: FoundRequest) => void;
}

export function SlowCard({ hours, onOpen }: SlowCardProps) {
  const loaded = useLoaded<FoundRequest[]>(`/api/traces?hours=${hours}`, REFRESH_MS);
  return (
    <Card title="Самые долгие запросы" help="Нажмите на запрос, чтобы увидеть, на каком шаге он задержался.">
      <Answer loaded={loaded} empty="Запросов не было.">
        {(requests) =>
          requests.slice(0, ROWS).map((request) => (
            <RowButton key={request.trace_id} onClick={() => onOpen(request)}>
              <span className="min-w-0 flex-1 truncate">{operationTitle(request.op)}</span>
              <time className="text-xs text-ink-soft">{formatClock(request.started_ms)}</time>
              <span className="tabular-nums">{formatMs(request.took_ms)}</span>
            </RowButton>
          ))
        }
      </Answer>
    </Card>
  );
}

/** Последнее измерение каждой операции, от медленных к быстрым. */
export function OperationsCard({ hours }: { hours: number }) {
  const loaded = useLoaded<Series[]>(`/api/chart/operations?hours=${hours}`, REFRESH_MS);
  const rows = (loaded.data ?? [])
    .map(({ name, points }) => ({ name, ms: points.findLast(([, value]) => value !== null)?.[1] ?? 0 }))
    .sort((a, b) => b.ms - a.ms);
  const longest = Math.max(...rows.map((row) => row.ms), 0.001);
  return (
    <Card title="Скорость по операциям" help="За столько сервер отвечает на 95 запросов из 100, отдельно по каждой операции.">
      <Answer loaded={{ ...loaded, data: loaded.data && rows }} empty="Измерений пока нет.">
        {(operations) =>
          operations.slice(0, ROWS).map(({ name, ms }) => (
            <div key={name} className="py-1.5 text-sm">
              <div className="flex justify-between gap-3">
                <span className="truncate">{operationTitle(name)}</span>
                <span className="tabular-nums">{formatMs(ms)}</span>
              </div>
              <div className="mt-1 h-1.5 rounded-sm bg-soft">
                <div className="h-1.5 min-w-0.5 rounded-sm bg-series" style={{ width: `${(ms / longest) * 100}%` }} />
              </div>
            </div>
          ))
        }
      </Answer>
    </Card>
  );
}

export function ChecksCard({ checks, now }: { checks: Checks | null; now: number }) {
  return (
    <Card title="Автотесты" help="Итог последнего just check на этом компьютере. Покрытие ниже 95% не проходит проверку.">
      {!checks && <p className="text-sm text-ink-soft">Ещё не запускались. Запуск: just check</p>}
      {checks?.steps.map((step) => (
        <div key={step.title} className="flex items-center gap-3 border-t border-line py-2 text-sm first-of-type:border-t-0">
          <StateIcon state={step.is_ok ? "works" : "down"} />
          <span className="flex-1">{step.title}</span>
          <span className="text-xs text-ink-soft">
            {[
              step.is_ok ? "прошли" : "не прошли",
              step.tests === null ? "" : plural(step.tests, "тест", "теста", "тестов"),
              step.coverage === null ? "" : `покрытие ${formatPercent(step.coverage)}`,
            ]
              .filter(Boolean)
              .join(", ")}
          </span>
        </div>
      ))}
      {checks && <p className="mt-2 text-xs text-ink-soft">{formatAgo(checks.at_ms, now)}</p>}
    </Card>
  );
}

const GIB = 1024 ** 3;

export function MachineCard({ overview, now }: { overview: Overview; now: number }) {
  const { load, numbers } = overview.latest;
  const bars = [
    ["Процессор", load.cpu_percent, ""],
    ["Память", load.memory_percent, ""],
    ["Диск", load.disk_percent, `, свободно ${Math.floor(load.disk_free_bytes / GIB)} ГБ`],
  ] as const;
  return (
    <Card title="Компьютер сервера" help="Предупреждение появится, если процессор или память пять минут подряд заняты больше чем на 92% либо на диске мало места.">
      {bars.map(([title, percent, more]) => (
        <div key={title} className="mb-3 text-sm">
          {title} {Math.round(percent)}%{more}
          <div className="mt-1 h-1.5 rounded-sm bg-soft">
            <div className="h-1.5 rounded-sm bg-series" style={{ width: `${percent}%` }} />
          </div>
        </div>
      ))}
      <p className="text-xs text-ink-soft">
        Резервная копия: {numbers.last_backup_ms === null ? "нет" : formatAgo(numbers.last_backup_ms, now)}
      </p>
    </Card>
  );
}

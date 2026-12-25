import { AlertTriangle, CheckCircle2, HelpCircle, XCircle } from "lucide-react";
import type { State } from "./api";

const LOOKS = {
  works: { Icon: CheckCircle2, color: "text-good", label: "работает" },
  degraded: { Icon: AlertTriangle, color: "text-warning", label: "с перебоями" },
  down: { Icon: XCircle, color: "text-critical", label: "не работает" },
  unknown: { Icon: HelpCircle, color: "text-ink-soft", label: "нет данных" },
};

export function StateIcon({ state, size = 16 }: { state: State | null; size?: number }) {
  const { Icon, color } = LOOKS[state ?? "unknown"];
  return <Icon size={size} className={`shrink-0 ${color}`} aria-hidden />;
}

/** Значок со словом: один цвет различают не все. */
export function StateMark({ state }: { state: State | null }) {
  return (
    <span className="inline-flex items-center gap-1.5 text-sm">
      <StateIcon state={state} />
      {LOOKS[state ?? "unknown"].label}
    </span>
  );
}

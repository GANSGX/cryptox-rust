//! Счетчики и гистограммы операций в формате Prometheus.

use cryptox_proto::ClientWireOp;
use dashmap::DashMap;
use std::{
    fmt::Write as _,
    sync::atomic::{AtomicU64, Ordering},
    time::Duration,
};

/// Границы столбиков гистограммы, миллисекунды. Цель для отправки: 50 мс.
const BUCKETS_MS: [u64; 11] = [1, 5, 10, 25, 50, 100, 250, 500, 1_000, 2_500, 10_000];

/// Чем кончилась операция.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Done,
    /// Отказ по делу: неверный пароль, нет прав, испорченный запрос.
    Refused,
    /// Человек или адрес превысил предел запросов.
    Limited,
    /// Сервер не справился: диск, база, внутренняя ошибка.
    Failed,
}

impl Outcome {
    const ALL: [Self; 4] = [Self::Done, Self::Refused, Self::Limited, Self::Failed];

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Done => "done",
            Self::Refused => "refused",
            Self::Limited => "limited",
            Self::Failed => "failed",
        }
    }
}

#[derive(Default)]
struct Stats {
    outcomes: [AtomicU64; Outcome::ALL.len()],
    buckets: [AtomicU64; BUCKETS_MS.len()],
    total_micros: AtomicU64,
}

#[derive(Default)]
pub struct Operations {
    by_label: DashMap<&'static str, Stats>,
}

impl Operations {
    pub fn record(&self, op: Option<ClientWireOp>, outcome: Outcome, spent: Duration) {
        let label = op.map_or("other", ClientWireOp::label);
        let stats = self.by_label.entry(label).or_default().downgrade();
        let add = |counter: &AtomicU64, value| counter.fetch_add(value, Ordering::Relaxed);
        add(&stats.outcomes[outcome as usize], 1);
        let micros = u64::try_from(spent.as_micros()).unwrap_or(u64::MAX);
        add(&stats.total_micros, micros);
        let fits = BUCKETS_MS.iter().position(|ms| micros <= ms * 1_000);
        if let Some(bucket) = fits {
            add(&stats.buckets[bucket], 1);
        }
    }

    pub fn render(&self, out: &mut String) {
        let mut labels: Vec<_> = self.by_label.iter().map(|entry| *entry.key()).collect();
        labels.sort_unstable();
        let read = |counter: &AtomicU64| counter.load(Ordering::Relaxed);
        out.push_str("# TYPE cryptox_operations_total counter\n");
        for op in &labels {
            let Some(stats) = self.by_label.get(op) else {
                continue;
            };
            for outcome in Outcome::ALL {
                let count = read(&stats.outcomes[outcome as usize]);
                let outcome = outcome.label();
                let _ = writeln!(
                    out,
                    "cryptox_operations_total{{op=\"{op}\",outcome=\"{outcome}\"}} {count}"
                );
            }
        }
        let name = "cryptox_operation_duration_seconds";
        let _ = writeln!(out, "# TYPE {name} histogram");
        for op in &labels {
            let Some(stats) = self.by_label.get(op) else {
                continue;
            };
            let mut within = 0;
            for (bucket, ms) in stats.buckets.iter().zip(BUCKETS_MS) {
                within += read(bucket);
                let le = Duration::from_millis(ms).as_secs_f64();
                let _ = writeln!(out, "{name}_bucket{{op=\"{op}\",le=\"{le}\"}} {within}");
            }
            let count: u64 = stats.outcomes.iter().map(read).sum();
            let sum = Duration::from_micros(read(&stats.total_micros)).as_secs_f64();
            // Запись могла попасть между двумя чтениями, а столбики обязаны не убывать
            let count = count.max(within);
            let _ = writeln!(out, "{name}_bucket{{op=\"{op}\",le=\"+Inf\"}} {count}");
            let _ = writeln!(out, "{name}_sum{{op=\"{op}\"}} {sum}");
            let _ = writeln!(out, "{name}_count{{op=\"{op}\"}} {count}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_operation_lands_in_its_own_bucket_and_outcome() {
        let operations = Operations::default();
        let send = Some(ClientWireOp::SendChatMessage);
        for (outcome, micros) in [
            (Outcome::Done, 1_000),
            (Outcome::Done, 1_001),
            (Outcome::Failed, 50_000),
            // Дольше последнего столбика: видно только в общем числе
            (Outcome::Limited, 11_000_000),
        ] {
            operations.record(send, outcome, Duration::from_micros(micros));
        }
        operations.record(None, Outcome::Refused, Duration::ZERO);
        let mut text = String::new();
        operations.render(&mut text);
        let name = "cryptox_operation_duration_seconds";
        for line in [
            r#"cryptox_operations_total{op="message_send",outcome="done"} 2"#.to_string(),
            r#"cryptox_operations_total{op="message_send",outcome="refused"} 0"#.to_string(),
            r#"cryptox_operations_total{op="message_send",outcome="limited"} 1"#.to_string(),
            r#"cryptox_operations_total{op="message_send",outcome="failed"} 1"#.to_string(),
            r#"cryptox_operations_total{op="other",outcome="refused"} 1"#.to_string(),
            format!(r#"{name}_bucket{{op="message_send",le="0.001"}} 1"#),
            format!(r#"{name}_bucket{{op="message_send",le="0.005"}} 2"#),
            format!(r#"{name}_bucket{{op="message_send",le="0.05"}} 3"#),
            format!(r#"{name}_bucket{{op="message_send",le="10"}} 3"#),
            format!(r#"{name}_bucket{{op="message_send",le="+Inf"}} 4"#),
            format!(r#"{name}_sum{{op="message_send"}} 11.052001"#),
            format!(r#"{name}_count{{op="message_send"}} 4"#),
        ] {
            assert!(text.lines().any(|l| l == line), "нет строки {line}\n{text}");
        }
    }
}

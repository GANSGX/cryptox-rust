//! Чтение метрик мессенджера: счетчики операций и отдельные числа.

use std::collections::{BTreeMap, HashMap};

/// Сколько операций одного вида и чем они кончились с запуска сервера.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    pub done: u64,
    pub refused: u64,
    pub limited: u64,
    pub failed: u64,
    /// Уложились в `SLOW_SECONDS`.
    pub quick: u64,
}

/// Дольше этого человек замечает задержку. Граница совпадает со столбиком гистограммы.
pub const SLOW_SECONDS: &str = "1";

impl Counts {
    /// Все, что сервер выполнял, без отсеянных пределом.
    #[must_use]
    pub const fn attempts(&self) -> u64 {
        self.done + self.refused + self.failed
    }

    #[must_use]
    pub const fn slow(&self) -> u64 {
        (self.attempts() + self.limited).saturating_sub(self.quick)
    }

    /// Прирост с прошлого замера. После перезапуска счетчики начинаются с нуля.
    #[must_use]
    pub fn since(&self, before: &Self) -> Self {
        let is_restarted = self.done < before.done || self.failed < before.failed;
        let grown = |now: u64, was: u64| {
            if is_restarted {
                now
            } else {
                now.saturating_sub(was)
            }
        };
        Self {
            done: grown(self.done, before.done),
            refused: grown(self.refused, before.refused),
            limited: grown(self.limited, before.limited),
            failed: grown(self.failed, before.failed),
            quick: grown(self.quick, before.quick),
        }
    }

    #[must_use]
    pub const fn plus(&self, other: &Self) -> Self {
        Self {
            done: self.done + other.done,
            refused: self.refused + other.refused,
            limited: self.limited + other.limited,
            failed: self.failed + other.failed,
            quick: self.quick + other.quick,
        }
    }
}

/// Один снимок метрик.
#[derive(Clone, Debug, Default)]
pub struct Metrics {
    pub operations: HashMap<String, Counts>,
    /// Сколько операций уложилось в каждую границу, микросекунды. По всем видам вместе.
    pub within: BTreeMap<u64, u64>,
    values: HashMap<String, f64>,
}

impl Metrics {
    /// Разбирает текст Prometheus. Незнакомые строки пропускаются: метрик со временем станет больше.
    #[must_use]
    pub fn parse(text: &str) -> Self {
        let mut metrics = Self::default();
        for line in text.lines().filter(|line| !line.starts_with('#')) {
            let Some((name, value)) = line.rsplit_once(' ') else {
                continue;
            };
            let Ok(value) = value.parse::<f64>() else {
                continue;
            };
            metrics.add(name, value);
        }
        metrics
    }

    fn add(&mut self, series: &str, value: f64) {
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let count = value.max(0.0) as u64;
        let Some(op) = label(series, "op") else {
            self.values.insert(series.to_string(), value);
            return;
        };
        if series.starts_with("cryptox_operations_total{") {
            let counts = self.operations.entry(op.to_string()).or_default();
            match label(series, "outcome") {
                Some("done") => counts.done = count,
                Some("refused") => counts.refused = count,
                Some("limited") => counts.limited = count,
                Some("failed") => counts.failed = count,
                _ => {}
            }
        } else if series.starts_with("cryptox_operation_duration_seconds_bucket{") {
            let le = label(series, "le").unwrap_or_default();
            if le == SLOW_SECONDS {
                self.operations.entry(op.to_string()).or_default().quick = count;
            }
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let bound = match le.parse::<f64>() {
                Ok(seconds) if seconds.is_finite() => (seconds * 1e6).round() as u64,
                _ => u64::MAX,
            };
            *self.within.entry(bound).or_default() += count;
        }
    }

    /// За сколько миллисекунд сервер ответил 95 раз из 100 после снимка `before`.
    #[must_use]
    #[allow(clippy::cast_precision_loss)]
    pub fn latency_ms(&self, before: &Self) -> Option<f64> {
        let was = |bound: &u64| before.within.get(bound).copied().unwrap_or_default();
        let is_restarted = self.within.iter().any(|(bound, now)| *now < was(bound));
        let grown: Vec<_> = self
            .within
            .iter()
            .map(|(bound, now)| (*bound, if is_restarted { *now } else { now - was(bound) }))
            .collect();
        let total = grown.last()?.1;
        let wanted = 0.95 * total as f64;
        let (mut lower, mut below) = (0, 0);
        for (bound, count) in grown.iter().filter(|_| total > 0) {
            if *count as f64 >= wanted {
                // Дольше последней границы точнее не узнать
                let upper = if *bound == u64::MAX { lower } else { *bound };
                let share = (wanted - below as f64) / (count - below).max(1) as f64;
                return Some((lower as f64 + share * (upper - lower) as f64) / 1_000.0);
            }
            (lower, below) = (*bound, *count);
        }
        None
    }

    #[must_use]
    pub fn value(&self, series: &str) -> Option<f64> {
        self.values.get(series).copied()
    }

    /// Внутренние сервисы, которые предохранитель сейчас отключил.
    #[must_use]
    pub fn open_circuits(&self) -> Vec<&str> {
        const NAME: &str = "cryptox_circuit_breaker_state{";
        let mut open: Vec<_> = self
            .values
            .iter()
            .filter(|(series, value)| series.starts_with(NAME) && **value > 1.5)
            .filter_map(|(series, _)| label(series, "service"))
            .collect();
        open.sort_unstable();
        open
    }
}

fn label<'a>(series: &'a str, name: &str) -> Option<&'a str> {
    let labels = series.split_once('{')?.1.strip_suffix('}')?;
    labels.split(',').find_map(|pair| {
        let (key, value) = pair.split_once('=')?;
        (key == name).then(|| value.trim_matches('"'))
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    const TEXT: &str = r#"# TYPE cryptox_operations_total counter
cryptox_operations_total{op="message_send",outcome="done"} 90
cryptox_operations_total{op="message_send",outcome="refused"} 4
cryptox_operations_total{op="message_send",outcome="limited"} 2
cryptox_operations_total{op="message_send",outcome="failed"} 6
cryptox_operations_total{op="message_send",outcome="unheard"} 7
cryptox_operation_duration_seconds_bucket{op="message_send",le="0.5"} 80
cryptox_operation_duration_seconds_bucket{op="message_send",le="1"} 95
cryptox_circuit_breaker_state{service="messaging_svc"} 0
cryptox_circuit_breaker_state{service="auth_vault_svc"} 2
cryptox_open_sockets 12
broken
cryptox_accounts not-a-number
"#;

    #[test]
    fn reads_only_what_it_understands() {
        let metrics = Metrics::parse(TEXT);
        let send = metrics.operations["message_send"];
        assert_eq!(send.attempts(), 100);
        assert_eq!((send.limited, send.failed, send.slow()), (2, 6, 7));
        assert_eq!(metrics.value("cryptox_open_sockets"), Some(12.0));
        assert_eq!(metrics.value("cryptox_accounts"), None);
        assert_eq!(metrics.open_circuits(), ["auth_vault_svc"]);
    }

    #[test]
    fn latency_is_found_between_the_bounds() {
        let of = |quick, middle, all| {
            Metrics::parse(&format!(
                "cryptox_operation_duration_seconds_bucket{{op=\"a\",le=\"0.01\"}} {quick}\n\
                 cryptox_operation_duration_seconds_bucket{{op=\"a\",le=\"0.05\"}} {middle}\n\
                 cryptox_operation_duration_seconds_bucket{{op=\"a\",le=\"+Inf\"}} {all}\n"
            ))
        };
        let empty = Metrics::default();
        assert_eq!(empty.latency_ms(&empty), None);
        assert_eq!(of(5, 5, 5).latency_ms(&of(5, 5, 5)), None, "ничего нового");
        // 95-я из ста лежит ровно посередине между 10 и 50 мс
        assert_eq!(of(90, 100, 100).latency_ms(&empty), Some(30.0));
        assert_eq!(of(190, 200, 200).latency_ms(&of(100, 100, 100)), Some(30.0));
        assert_eq!(of(90, 100, 100).latency_ms(&of(500, 500, 500)), Some(30.0));
        assert_eq!(
            of(0, 0, 10).latency_ms(&empty),
            Some(50.0),
            "дольше границы"
        );
    }

    #[test]
    fn growth_survives_a_restart_of_the_messenger() {
        let of = |done, failed| Counts {
            done,
            failed,
            quick: done,
            ..Counts::default()
        };
        assert_eq!(of(15, 3).since(&of(10, 1)), of(5, 2));
        assert_eq!(of(4, 1).since(&of(10, 1)), of(4, 1), "счет начат заново");
        assert_eq!(of(4, 1).plus(&of(1, 2)), of(5, 3));
    }
}

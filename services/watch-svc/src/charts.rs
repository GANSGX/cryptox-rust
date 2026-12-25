//! Графики из Prometheus. Запросы заданы здесь: страница выбирает только название и период.

use crate::{HOUR_MS, http::Http};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Точек на графике больше, чем пикселей у линии, не нужно.
const POINTS: u64 = 240;
/// Не чаще, чем Prometheus опрашивает сервер.
const MIN_STEP_SECONDS: u64 = 15;
const MAX_HOURS: u64 = 24 * 30;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Chart {
    Latency,
    Messages,
    Failures,
    Online,
    /// Скорость каждой операции отдельно.
    Operations,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct Series {
    /// Операция. Пусто, если линия одна.
    pub name: String,
    /// Время и значение. `None`: в эту минуту измерять было нечего.
    pub points: Vec<(u64, Option<f64>)>,
}

#[derive(Deserialize)]
struct Reply {
    data: Data,
}

#[derive(Deserialize)]
struct Data {
    result: Vec<Row>,
}

#[derive(Deserialize)]
struct Row {
    metric: HashMap<String, String>,
    values: Vec<(f64, String)>,
}

impl Chart {
    const fn query(self) -> &'static str {
        match self {
            Self::Latency => {
                "1000 * histogram_quantile(0.95, sum by (le) \
                 (rate(cryptox_operation_duration_seconds_bucket[5m])))"
            }
            Self::Messages => {
                "60 * sum(rate(cryptox_operations_total{op=\"message_send\",outcome=\"done\"}[5m]))"
            }
            Self::Failures => {
                "100 * sum(rate(cryptox_operations_total{outcome=\"failed\"}[5m])) \
                 / (sum(rate(cryptox_operations_total[5m])) > 0)"
            }
            Self::Online => "sum(cryptox_open_sockets)",
            Self::Operations => {
                "1000 * histogram_quantile(0.95, sum by (le, op) \
                 (rate(cryptox_operation_duration_seconds_bucket[5m])))"
            }
        }
    }
}

pub fn read(
    http: &Http,
    prometheus: &str,
    chart: Chart,
    now_ms: u64,
    hours: u64,
) -> Result<Vec<Series>, String> {
    let hours = hours.clamp(1, MAX_HOURS);
    let step = (hours * 3_600 / POINTS).max(MIN_STEP_SECONDS);
    // Ровная сетка: иначе линия дрожала бы при каждом обновлении
    let end = now_ms / 1_000 / step * step;
    let start = end.saturating_sub(hours * HOUR_MS / 1_000);
    let reply: Reply = http.json(
        &format!("{prometheus}/api/v1/query_range"),
        &[
            ("query", chart.query().to_string()),
            ("start", start.to_string()),
            ("end", end.to_string()),
            ("step", step.to_string()),
        ],
    )?;
    let mut series: Vec<_> = reply
        .data
        .result
        .into_iter()
        .map(|row| Series {
            name: row.metric.get("op").cloned().unwrap_or_default(),
            points: on_grid(&row.values, start, end, step),
        })
        .collect();
    series.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(series)
}

/// Prometheus пропускает точки без данных, а на графике на их месте должен быть разрыв.
fn on_grid(values: &[(f64, String)], start: u64, end: u64, step: u64) -> Vec<(u64, Option<f64>)> {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let known: HashMap<u64, f64> = values
        .iter()
        .filter_map(|(at, value)| Some((*at as u64, value.parse::<f64>().ok()?)))
        .filter(|(_, value)| value.is_finite())
        .collect();
    (start..=end)
        .step_by(usize::try_from(step).unwrap_or(1).max(1))
        .map(|at| (at * 1_000, known.get(&at).copied()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_measurements_become_gaps() {
        let values = [
            (0.0, "1.5".to_string()),
            (30.0, "NaN".to_string()),
            (45.0, "2".to_string()),
        ];
        assert_eq!(
            on_grid(&values, 0, 45, 15),
            [
                (0, Some(1.5)),
                (15_000, None),
                (30_000, None),
                (45_000, Some(2.0))
            ]
        );
    }
}

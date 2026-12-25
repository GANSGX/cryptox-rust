//! Журнал мессенджера из Loki: строки, повторяющиеся ошибки и их объяснения.

use crate::{HOUR_MS, advice::Advice, http::Http};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};

/// Столько строк хватает и экрану, и подсчету повторов.
const MAX_LINES: usize = 1_000;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Level {
    #[default]
    All,
    /// Ошибки и предупреждения.
    Errors,
}

#[derive(Clone, Debug, Default)]
pub struct Filter {
    pub from_ms: u64,
    pub to_ms: u64,
    pub level: Level,
    /// Искать в тексте.
    pub text: String,
    /// Строки одного запроса.
    pub trace_id: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Line {
    pub at_ms: u64,
    pub level: String,
    pub text: String,
    pub details: String,
    /// Файл и строка кода.
    pub place: String,
    pub trace_id: String,
}

/// Одна и та же ошибка, сколько бы раз она ни случилась.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Repeated {
    pub text: String,
    pub place: String,
    pub details: String,
    pub level: String,
    pub count: usize,
    pub first_ms: u64,
    pub last_ms: u64,
    pub trace_id: String,
    /// Впервые за сутки появилась в последний час.
    pub is_new: bool,
    pub advice: Advice,
}

#[derive(Deserialize)]
struct Reply {
    data: Data,
}

#[derive(Deserialize)]
struct Data {
    result: Vec<Stream>,
}

#[derive(Deserialize)]
struct Stream {
    stream: HashMap<String, String>,
    values: Vec<(String, String)>,
}

/// Строка в кавычках для запроса: поиск не должен превратиться в часть запроса.
fn quoted(text: &str) -> String {
    serde_json::Value::from(text).to_string()
}

fn query_of(filter: &Filter) -> String {
    let mut query = r#"{service_name="cryptox"}"#.to_string();
    if filter.level == Level::Errors {
        query.push_str(r#" | severity_text=~"ERROR|WARN""#);
    }
    if !filter.trace_id.is_empty() {
        query.push_str(&format!(" | trace_id={}", quoted(&filter.trace_id)));
    }
    if !filter.text.is_empty() {
        query.push_str(&format!(" |= {}", quoted(&filter.text)));
    }
    query
}

fn lines_of(reply: Reply) -> Vec<Line> {
    let mut lines: Vec<_> = reply
        .data
        .result
        .into_iter()
        .flat_map(|stream| {
            let get = |name: &str| stream.stream.get(name).cloned().unwrap_or_default();
            let file = get("code_filepath").replace('\\', "/");
            let place = if file.is_empty() {
                file
            } else {
                format!("{file}:{}", get("code_lineno"))
            };
            let sample = Line {
                at_ms: 0,
                level: get("severity_text").to_lowercase(),
                text: String::new(),
                details: get("error"),
                place,
                trace_id: get("trace_id"),
            };
            stream.values.into_iter().map(move |(at, text)| Line {
                at_ms: at.parse::<u64>().unwrap_or_default() / 1_000_000,
                text,
                ..sample.clone()
            })
        })
        .collect();
    lines.sort_by_key(|line| std::cmp::Reverse(line.at_ms));
    lines
}

/// От новых к старым.
pub fn read(http: &Http, loki: &str, filter: &Filter) -> Result<Vec<Line>, String> {
    let nanos = |ms: u64| format!("{ms}000000");
    let reply = http.json(
        &format!("{loki}/loki/api/v1/query_range"),
        &[
            ("query", query_of(filter)),
            ("start", nanos(filter.from_ms)),
            ("end", nanos(filter.to_ms)),
            ("limit", MAX_LINES.to_string()),
            ("direction", "backward".to_string()),
        ],
    )?;
    Ok(lines_of(reply))
}

/// Складывает одинаковые ошибки. Сначала новые, потом самые частые.
#[must_use]
pub fn repeated(now_ms: u64, lines: &[Line]) -> Vec<Repeated> {
    let mut groups: BTreeMap<(&str, &str), Repeated> = BTreeMap::new();
    for line in lines {
        let group = groups
            .entry((&line.place, &line.text))
            .or_insert_with(|| Repeated {
                text: line.text.clone(),
                place: line.place.clone(),
                details: line.details.clone(),
                level: line.level.clone(),
                count: 0,
                first_ms: line.at_ms,
                last_ms: line.at_ms,
                trace_id: line.trace_id.clone(),
                is_new: false,
                advice: Advice::for_journal(&line.text),
            });
        group.count += 1;
        group.first_ms = group.first_ms.min(line.at_ms);
        group.last_ms = group.last_ms.max(line.at_ms);
    }
    let mut groups: Vec<_> = groups.into_values().collect();
    for group in &mut groups {
        group.is_new = now_ms.saturating_sub(group.first_ms) < HOUR_MS;
    }
    groups.sort_by_key(|group| std::cmp::Reverse((group.is_new, group.count, group.last_ms)));
    groups
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(at_ms: u64, text: &str) -> Line {
        Line {
            at_ms,
            level: "error".to_string(),
            text: text.to_string(),
            details: String::new(),
            place: "src/a.rs:1".to_string(),
            trace_id: String::new(),
        }
    }

    #[test]
    fn a_search_cannot_change_the_query() {
        let filter = Filter {
            level: Level::Errors,
            text: r#"диск" | drop "#.to_string(),
            trace_id: "ab".to_string(),
            ..Filter::default()
        };
        assert_eq!(
            query_of(&filter),
            r#"{service_name="cryptox"} | severity_text=~"ERROR|WARN" | trace_id="ab" |= "диск\" | drop ""#
        );
        assert_eq!(query_of(&Filter::default()), r#"{service_name="cryptox"}"#);
    }

    #[test]
    fn the_same_error_is_shown_once_with_its_count() {
        let now = 100 * HOUR_MS;
        let lines = [
            line(now - 5, "новая"),
            line(now - 10, "частая"),
            line(now - 3 * HOUR_MS, "частая"),
            line(now - 2 * HOUR_MS, "редкая"),
        ];
        let groups = repeated(now, &lines);
        let seen: Vec<_> = groups
            .iter()
            .map(|g| (g.text.as_str(), g.count, g.is_new))
            .collect();
        assert_eq!(
            seen,
            [
                ("новая", 1, true),
                ("частая", 2, false),
                ("редкая", 1, false)
            ]
        );
        assert_eq!(groups[1].first_ms, now - 3 * HOUR_MS);
        assert_eq!(groups[1].last_ms, now - 10);
    }
}

//! Путь запроса из Tempo: через какие шаги он прошел и где задержался.

use crate::http::Http;
use serde::{Deserialize, Serialize};

const MAX_FOUND: usize = 50;

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Found {
    pub trace_id: String,
    pub op: String,
    pub started_ms: u64,
    pub took_ms: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Step {
    /// Имя шага в коде. Человеческое название подставляет страница.
    pub name: String,
    pub op: String,
    pub outcome: String,
    /// Через сколько от начала запроса.
    pub after_ms: f64,
    pub took_ms: f64,
    /// Насколько глубоко вложен.
    pub depth: usize,
}

#[derive(Clone, Debug, Default)]
pub struct Search {
    pub from_ms: u64,
    pub to_ms: u64,
    pub op: String,
    pub longer_than_ms: u64,
    pub only_failed: bool,
}

#[derive(Deserialize)]
struct SearchReply {
    #[serde(default)]
    traces: Vec<SearchRow>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SearchRow {
    #[serde(rename = "traceID")]
    trace_id: String,
    #[serde(default)]
    start_time_unix_nano: String,
    span_sets: Option<Vec<SpanSet>>,
}

#[derive(Deserialize)]
struct SpanSet {
    spans: Vec<FoundSpan>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct FoundSpan {
    duration_nanos: String,
    #[serde(default)]
    attributes: Vec<Attribute>,
}

#[derive(Deserialize)]
struct Attribute {
    key: String,
    value: Value,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Value {
    string_value: Option<String>,
}

fn attribute(attributes: &[Attribute], name: &str) -> String {
    let found = attributes.iter().find(|a| a.key == name);
    let value = found.and_then(|a| a.value.string_value.clone());
    value.unwrap_or_default()
}

/// Только то, из чего состоят названия операций: остальное могло бы изменить запрос.
fn is_plain_name(op: &str) -> bool {
    op.bytes().all(|b| b.is_ascii_lowercase() || b == b'_')
}

fn is_trace_id(id: &str) -> bool {
    (1..=32).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_hexdigit())
}

fn query_of(search: &Search) -> String {
    let mut query = r#"{ resource.service.name = "cryptox" && name = "operation""#.to_string();
    if !search.op.is_empty() && is_plain_name(&search.op) {
        query.push_str(&format!(r#" && span.op = "{}""#, search.op));
    }
    if search.longer_than_ms > 0 {
        query.push_str(&format!(" && duration > {}ms", search.longer_than_ms));
    }
    if search.only_failed {
        query.push_str(r#" && span.outcome = "failed""#);
    }
    query.push_str(" } | select(span.op)");
    query
}

#[allow(clippy::cast_precision_loss)]
fn millis(nanos: u64) -> f64 {
    nanos as f64 / 1_000_000.0
}

fn nanos(text: &str) -> u64 {
    text.parse().unwrap_or_default()
}

/// Запросы от самых долгих.
pub fn search(http: &Http, tempo: &str, search: &Search) -> Result<Vec<Found>, String> {
    let reply: SearchReply = http.json(
        &format!("{tempo}/api/search"),
        &[
            ("q", query_of(search)),
            ("start", (search.from_ms / 1_000).to_string()),
            ("end", (search.to_ms / 1_000 + 1).to_string()),
            ("limit", MAX_FOUND.to_string()),
        ],
    )?;
    let mut found: Vec<_> = reply
        .traces
        .into_iter()
        .filter_map(|row| {
            let span = row
                .span_sets?
                .into_iter()
                .flat_map(|set| set.spans)
                .next()?;
            Some(Found {
                trace_id: row.trace_id,
                op: attribute(&span.attributes, "op"),
                started_ms: nanos(&row.start_time_unix_nano) / 1_000_000,
                took_ms: millis(nanos(&span.duration_nanos)),
            })
        })
        .collect();
    found.sort_by(|a, b| b.took_ms.total_cmp(&a.took_ms));
    Ok(found)
}

#[derive(Deserialize)]
struct TraceReply {
    trace: Trace,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Trace {
    #[serde(default)]
    resource_spans: Vec<ResourceSpans>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ResourceSpans {
    #[serde(default)]
    scope_spans: Vec<ScopeSpans>,
}

#[derive(Deserialize)]
struct ScopeSpans {
    #[serde(default)]
    spans: Vec<Span>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Span {
    span_id: String,
    #[serde(default)]
    parent_span_id: String,
    name: String,
    start_time_unix_nano: String,
    end_time_unix_nano: String,
    #[serde(default)]
    attributes: Vec<Attribute>,
}

/// Шаги одного запроса в порядке выполнения.
pub fn read(http: &Http, tempo: &str, trace_id: &str) -> Result<Vec<Step>, String> {
    if !is_trace_id(trace_id) {
        return Err("нет такого запроса".to_string());
    }
    let reply: TraceReply = http.json(&format!("{tempo}/api/v2/traces/{trace_id}"), &[])?;
    let spans: Vec<_> = reply
        .trace
        .resource_spans
        .into_iter()
        .flat_map(|resource| resource.scope_spans)
        .flat_map(|scope| scope.spans)
        .collect();
    Ok(steps_of(&spans))
}

fn steps_of(spans: &[Span]) -> Vec<Step> {
    let started = |span: &Span| nanos(&span.start_time_unix_nano);
    let origin = spans.iter().map(started).min().unwrap_or_default();
    let mut order: Vec<_> = spans.iter().collect();
    // Вложенный шаг мог начаться в ту же долю секунды, что и внешний
    order.sort_by_key(|span| (started(span), depth_of(span, spans)));
    order
        .into_iter()
        .map(|span| Step {
            name: span.name.clone(),
            op: attribute(&span.attributes, "op"),
            outcome: attribute(&span.attributes, "outcome"),
            after_ms: millis(started(span) - origin),
            took_ms: millis(nanos(&span.end_time_unix_nano).saturating_sub(started(span))),
            depth: depth_of(span, spans),
        })
        .collect()
}

fn depth_of(span: &Span, spans: &[Span]) -> usize {
    let mut depth = 0;
    let mut parent = span.parent_span_id.as_str();
    // Предел на случай, если данные ссылаются сами на себя
    while depth < spans.len() {
        let Some(found) = spans.iter().find(|s| s.span_id == parent) else {
            break;
        };
        depth += 1;
        parent = &found.parent_span_id;
    }
    depth
}

#[cfg(test)]
mod tests {
    use super::*;

    fn span(id: &str, parent: &str, name: &str, start: u64, end: u64) -> Span {
        Span {
            span_id: id.to_string(),
            parent_span_id: parent.to_string(),
            name: name.to_string(),
            start_time_unix_nano: start.to_string(),
            end_time_unix_nano: end.to_string(),
            attributes: Vec::new(),
        }
    }

    #[test]
    fn steps_follow_each_other_and_know_their_place() {
        let spans = [
            span("c", "b", "disk_write", 3_000_000, 9_000_000),
            span("b", "a", "work", 1_000_000, 10_000_000),
            span("a", "", "operation", 1_000_000, 11_000_000),
        ];
        let steps = steps_of(&spans);
        let seen: Vec<_> = steps
            .iter()
            .map(|s| (s.name.as_str(), s.depth, s.after_ms, s.took_ms))
            .collect();
        assert_eq!(
            seen,
            [
                ("operation", 0, 0.0, 10.0),
                ("work", 1, 0.0, 9.0),
                ("disk_write", 2, 2.0, 6.0)
            ]
        );
        // Круговая ссылка не зависает
        let looped = [span("a", "b", "x", 0, 1), span("b", "a", "y", 0, 1)];
        assert_eq!(steps_of(&looped).len(), 2);
    }

    #[test]
    fn a_name_from_the_page_cannot_change_the_query() {
        let mut search = Search {
            op: "message_send".to_string(),
            longer_than_ms: 100,
            only_failed: true,
            ..Search::default()
        };
        let query = query_of(&search);
        assert!(query.contains(r#"&& span.op = "message_send" && duration > 100ms"#));
        assert!(query.contains(r#"span.outcome = "failed""#));
        search.op = r#"x" || true || ""#.to_string();
        assert!(!query_of(&search).contains("true"));
        assert!(is_trace_id("0af7651916cd43dd8448eb211c80319c"));
        for id in ["", "../metrics", "0af7651916cd43dd8448eb211c80319c0"] {
            assert!(!is_trace_id(id), "{id}");
        }
    }
}

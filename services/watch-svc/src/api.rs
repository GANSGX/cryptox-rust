//! Публичный и внутренний адреса.

use crate::{
    HOUR_MS,
    charts::{self, Chart},
    history::uptime,
    incidents::Incident,
    journal::{self, Filter, Level},
    pages,
    services::{Service, State as ServiceState},
    traces::{self, Search},
    watcher::{CHECK_EVERY, Watcher, lock},
};
use axum::{
    Json, Router,
    extract::{Path, Query, Request, State},
    http::{HeaderValue, StatusCode, header},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::get,
};
use embedded_page::only_own_hosts;
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::Arc;
use tower_http::compression::CompressionLayer;

type Shared = State<Arc<Watcher>>;

/// Без свежей проверки страница не имеет права говорить, что все работает.
const STALE_AFTER_MS: u64 = 4 * 1_000 * CHECK_EVERY.as_secs();
const MAX_HOURS: u64 = 24 * 30;

/// Открыт всем: только то, что понятно и важно людям.
pub fn public_router(watcher: Arc<Watcher>) -> Router {
    Router::new()
        .route("/", get(pages::status))
        .route("/status", get(pages::status))
        .route("/api/status", get(public_status))
        .route("/healthz", get(|| async { "ok" }))
        .layer(CompressionLayer::new())
        .layer(middleware::from_fn(safe_headers))
        .with_state(watcher)
}

/// Дашборд. Только для своих.
pub fn admin_router(watcher: Arc<Watcher>) -> Router {
    let own = middleware::from_fn_with_state(watcher.config.admin_hosts.clone(), only_own_hosts);
    Router::new()
        .route("/", get(pages::dashboard))
        .route("/api/status", get(public_status))
        .route("/api/overview", get(overview))
        .route("/api/errors", get(errors))
        .route("/api/journal", get(read_journal))
        .route("/api/chart/{chart}", get(chart))
        .route("/api/traces", get(find_traces))
        .route("/api/trace/{id}", get(trace))
        .layer(CompressionLayer::new())
        .layer(own)
        .layer(middleware::from_fn(safe_headers))
        .with_state(watcher)
}

async fn safe_headers(req: Request, next: Next) -> Response {
    let mut resp = next.run(req).await;
    let headers = resp.headers_mut();
    for (name, value) in [
        (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
        (header::X_FRAME_OPTIONS, "DENY"),
        (header::REFERRER_POLICY, "no-referrer"),
    ] {
        headers.insert(name, HeaderValue::from_static(value));
    }
    headers
        .entry(header::CACHE_CONTROL)
        .or_insert(HeaderValue::from_static("no-store"));
    resp
}

/// Сбои за 90 дней и доступность каждого сервиса.
async fn public_status(State(watcher): Shared) -> Json<Value> {
    let now_ms = crate::now_ms();
    let latest = watcher.latest();
    let is_fresh = now_ms.saturating_sub(latest.checked_ms) < STALE_AFTER_MS;
    let history = lock(&watcher.history);
    let services: Vec<_> = Service::ALL
        .into_iter()
        .map(|service| {
            let known = latest.services.iter().find(|(name, _)| *name == service);
            let state: Option<ServiceState> = known.map(|(_, state)| *state).filter(|_| is_fresh);
            let days = history.days(now_ms, service);
            json!({
                "id": service,
                "title": service.title(),
                "state": state,
                "uptime": uptime(days.iter().map(|(_, day)| *day)),
                "days": days.iter().map(|(at_ms, day)| json!({
                    "at_ms": at_ms,
                    "works": day.works,
                    "degraded": day.degraded,
                    "down": day.down,
                })).collect::<Vec<_>>(),
            })
        })
        .collect();
    let incidents: Vec<Incident> = history.incidents().cloned().collect();
    Json(json!({
        "checked_ms": latest.checked_ms,
        "is_fresh": is_fresh,
        "services": services,
        "incidents": incidents,
    }))
}

async fn overview(State(watcher): Shared) -> Json<Value> {
    let checks = tokio::fs::read(&watcher.config.checks).await.ok();
    let checks: Option<Value> = checks.and_then(|bytes| serde_json::from_slice(&bytes).ok());
    let latest = watcher.latest();
    let is_fresh = crate::now_ms().saturating_sub(latest.checked_ms) < STALE_AFTER_MS;
    Json(json!({
        "is_fresh": is_fresh,
        "latest": latest,
        "titles": Service::ALL.map(|service| (service, service.title())),
        "checks": checks,
        "stores": {
            "charts": watcher.config.prometheus.is_some(),
            "journal": watcher.config.loki.is_some(),
            "traces": watcher.config.tempo.is_some(),
        },
        "telegram": watcher.config.telegram.is_some(),
    }))
}

/// Почему блок дашборда пуст. Страница показывает это вместо данных.
struct Unavailable(String);

impl IntoResponse for Unavailable {
    fn into_response(self) -> Response {
        let body = Json(json!({ "error": self.0 }));
        (StatusCode::SERVICE_UNAVAILABLE, body).into_response()
    }
}

/// Спрашивает хранилище вне потоков сети.
async fn ask<T: Send + 'static>(
    watcher: Arc<Watcher>,
    name: &'static str,
    url: fn(&Watcher) -> Option<&String>,
    work: impl FnOnce(&Watcher, &str) -> Result<T, String> + Send + 'static,
) -> Result<Json<T>, Unavailable> {
    let Some(address) = url(&watcher).cloned() else {
        return Err(Unavailable(format!(
            "{name}: хранилище не подключено. Запустите just observe"
        )));
    };
    let done = tokio::task::spawn_blocking(move || work(&watcher, &address)).await;
    match done.unwrap_or_else(|_| Err("внутренняя ошибка".to_string())) {
        Ok(found) => Ok(Json(found)),
        Err(e) => Err(Unavailable(format!("{name}: {e}"))),
    }
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Ask {
    hours: Option<u64>,
    level: Level,
    text: String,
    trace: String,
    op: String,
    longer_ms: u64,
    failed: bool,
}

impl Ask {
    fn period(&self) -> (u64, u64) {
        let now_ms = crate::now_ms();
        let hours = self.hours.unwrap_or(24).clamp(1, MAX_HOURS);
        (now_ms.saturating_sub(hours * HOUR_MS), now_ms)
    }

    fn filter(&self) -> Filter {
        let (from_ms, to_ms) = self.period();
        Filter {
            from_ms,
            to_ms,
            level: self.level,
            text: self.text.clone(),
            trace_id: self.trace.clone(),
        }
    }
}

const JOURNAL: &str = "Журнал";
const TRACES: &str = "Пути запросов";

async fn errors(State(watcher): Shared, Query(ask_for): Query<Ask>) -> impl IntoResponse {
    let filter = Filter {
        level: Level::Errors,
        ..ask_for.filter()
    };
    ask(
        watcher,
        JOURNAL,
        |w| w.config.loki.as_ref(),
        move |w, loki| {
            let lines = journal::read(&w.stores, loki, &filter)?;
            Ok(journal::repeated(filter.to_ms, &lines))
        },
    )
    .await
}

async fn read_journal(State(watcher): Shared, Query(ask_for): Query<Ask>) -> impl IntoResponse {
    let filter = ask_for.filter();
    ask(
        watcher,
        JOURNAL,
        |w| w.config.loki.as_ref(),
        move |w, loki| journal::read(&w.stores, loki, &filter),
    )
    .await
}

async fn chart(
    State(watcher): Shared,
    Path(chart): Path<Chart>,
    Query(ask_for): Query<Ask>,
) -> impl IntoResponse {
    let hours = ask_for.hours.unwrap_or(24);
    ask(
        watcher,
        "Графики",
        |w| w.config.prometheus.as_ref(),
        move |w, url| charts::read(&w.stores, url, chart, crate::now_ms(), hours),
    )
    .await
}

async fn find_traces(State(watcher): Shared, Query(ask_for): Query<Ask>) -> impl IntoResponse {
    let (from_ms, to_ms) = ask_for.period();
    let search = Search {
        from_ms,
        to_ms,
        op: ask_for.op,
        longer_than_ms: ask_for.longer_ms,
        only_failed: ask_for.failed,
    };
    ask(
        watcher,
        TRACES,
        |w| w.config.tempo.as_ref(),
        move |w, tempo| traces::search(&w.stores, tempo, &search),
    )
    .await
}

async fn trace(State(watcher): Shared, Path(id): Path<String>) -> impl IntoResponse {
    ask(
        watcher,
        TRACES,
        |w| w.config.tempo.as_ref(),
        move |w, tempo| traces::read(&w.stores, tempo, &id),
    )
    .await
}

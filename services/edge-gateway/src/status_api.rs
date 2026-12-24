//! Состояние узла: проверки готовности, метрики и страница статуса. Все, кроме `/healthz`,
//! доступно только на внутреннем адресе.

use crate::{
    cluster_mesh::{CircuitBreaker, CircuitState},
    state::GatewayState,
};
use axum::{
    Json,
    extract::State,
    http::{StatusCode, header},
    response::IntoResponse,
};
use serde_json::json;
use std::{fmt::Write as _, sync::Arc};

/// Процесс жив. Подробности посторонним не сообщаются.
pub async fn api_healthz() -> &'static str {
    "ok"
}

fn sidecars(state: &GatewayState) -> [(&'static str, &CircuitBreaker); 4] {
    let gateway = &state.gateway;
    [
        ("messaging-svc", gateway.messaging_circuit_breaker()),
        ("auth-vault-svc", gateway.auth_circuit_breaker()),
        ("user-directory-svc", gateway.directory_circuit_breaker()),
        ("presence-receipts-svc", gateway.presence_circuit_breaker()),
    ]
}

/// Готов ли узел принимать пользователей: без сообщений работать нельзя, остальное переживет сбой.
pub async fn api_readyz(State(state): State<Arc<GatewayState>>) -> impl IntoResponse {
    let is_ready = state.gateway.messaging_circuit_breaker().state() != CircuitState::Open;
    let code = if is_ready {
        StatusCode::OK
    } else {
        StatusCode::SERVICE_UNAVAILABLE
    };
    let circuits: serde_json::Map<_, _> = sidecars(&state)
        .into_iter()
        .map(|(name, breaker)| (name.to_string(), json!(breaker.state().as_str())))
        .collect();
    (
        code,
        Json(json!({ "ready": is_ready, "circuits": circuits })),
    )
}

pub async fn api_prometheus_metrics(State(state): State<Arc<GatewayState>>) -> impl IntoResponse {
    let mut body = state
        .gateway
        .render_prometheus_metrics(Some(&state.storage));
    let sockets: usize = state.active_ws_connections.iter().map(|count| *count).sum();
    let last_backup_ms = state.backups.as_ref().map_or(0, |b| b.last_success_ms());
    for (name, kind, value) in [
        (
            "cryptox_requests_rejected_total",
            "counter",
            state.limits.rejected(),
        ),
        ("cryptox_open_sockets", "gauge", sockets as u64),
        ("cryptox_accounts", "gauge", state.accounts.len() as u64),
        ("cryptox_disk_free_bytes", "gauge", state.disk.free_bytes()),
        ("cryptox_media_bytes", "gauge", state.media.total_bytes()),
        (
            "cryptox_last_backup_timestamp_seconds",
            "gauge",
            last_backup_ms / 1_000,
        ),
    ] {
        let _ = writeln!(body, "# TYPE {name} {kind}\n{name} {value}");
    }
    (
        [(
            header::CONTENT_TYPE,
            "text/plain; version=0.0.4; charset=utf-8",
        )],
        body,
    )
}

/// Данные для страницы `/status`.
pub async fn api_status_overview(State(state): State<Arc<GatewayState>>) -> impl IntoResponse {
    let sidecars = sidecars(&state);
    let is_open = |breaker: &CircuitBreaker| breaker.state() == CircuitState::Open;
    let overall_status = if sidecars.iter().any(|(_, breaker)| is_open(breaker)) {
        "PARTIAL_OUTAGE"
    } else {
        "OPERATIONAL"
    };
    // Шлюз и база отвечают, раз выполняется этот запрос
    let own =
        ["edge-gateway", "cryptox-storage"].map(|id| json!({ "id": id, "operational": true }));
    let others = sidecars.map(|(id, breaker)| {
        json!({
            "id": id,
            "operational": !is_open(breaker),
            "circuit_trips": breaker.trip_count(),
            "circuit_heals": breaker.auto_heal_count(),
        })
    });
    let services: Vec<_> = own.into_iter().chain(others).collect();
    Json(json!({ "overall_status": overall_status, "services": services }))
}

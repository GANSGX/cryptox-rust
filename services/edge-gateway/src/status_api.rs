//! Состояние узла: проверки готовности и метрики. Все, кроме `/healthz`,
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
    state.operations.render(&mut body);
    for (name, kind, value) in [
        (
            "cryptox_start_time_seconds",
            "gauge",
            state.started_ms / 1_000,
        ),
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

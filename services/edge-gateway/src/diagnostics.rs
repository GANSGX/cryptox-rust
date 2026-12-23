//! Имитация сбоев. Подключаются только при `CRYPTOX_ENABLE_DIAGNOSTICS=1`.

use crate::{cluster_mesh::CircuitBreaker, state::GatewayState};
use axum::{Json, extract::State, http::StatusCode, response::IntoResponse};
use serde::Deserialize;
use serde_json::json;
use std::sync::{Arc, atomic::Ordering};

#[derive(Deserialize)]
pub struct ChaosToggleReqDto {
    pub service: String,
    pub outage: bool,
}

fn set_breaker(breaker: &CircuitBreaker, outage: bool) {
    if outage {
        breaker.force_trip_open(GatewayState::now_ms());
    } else {
        breaker.force_auto_heal_closed();
    }
}

pub async fn api_chaos_toggle(
    State(state): State<Arc<GatewayState>>,
    Json(req): Json<ChaosToggleReqDto>,
) -> impl IntoResponse {
    let gateway = &state.gateway;
    match req.service.as_str() {
        "auth" => {
            state.auth_down.store(req.outage, Ordering::SeqCst);
            gateway.auth_service().set_simulated_outage(req.outage);
            set_breaker(gateway.auth_circuit_breaker(), req.outage);
        }
        "directory" => {
            state.directory_down.store(req.outage, Ordering::SeqCst);
            gateway.directory_service().set_simulated_outage(req.outage);
            set_breaker(gateway.directory_circuit_breaker(), req.outage);
        }
        "presence" => {
            state.presence_down.store(req.outage, Ordering::SeqCst);
            gateway.presence_service().set_simulated_outage(req.outage);
            set_breaker(gateway.presence_circuit_breaker(), req.outage);
        }
        _ => {
            return (
                StatusCode::BAD_REQUEST,
                Json(json!({ "error": "Неизвестный сервис" })),
            );
        }
    }
    (
        StatusCode::OK,
        Json(json!({ "service": req.service, "outage": req.outage })),
    )
}

pub async fn api_status_simulate_attack(
    State(state): State<Arc<GatewayState>>,
) -> impl IntoResponse {
    state.gateway.record_zero_trust_intrusion_blocked();
    Json(json!({ "intrusions_blocked": state.gateway.zero_trust_intrusions_blocked() }))
}

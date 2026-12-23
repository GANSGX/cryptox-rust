//! Состояние узла: проверки готовности, метрики и страница статуса.

use crate::{cluster_mesh::CircuitState, state::GatewayState};
use axum::{Json, extract::State, http::StatusCode, response::IntoResponse};
use std::sync::{Arc, atomic::Ordering};

pub async fn api_healthz() -> impl IntoResponse {
    (
        StatusCode::OK,
        Json(serde_json::json!({
            "status": "ok",
            "node": "cryptox-edge-gateway",
            "zero_trust_mesh": "XChaCha20-Poly1305+Ed25519",
        })),
    )
}

pub async fn api_readyz(State(state): State<Arc<GatewayState>>) -> impl IntoResponse {
    let gw = &state.gateway;
    let msg_cb = gw.messaging_circuit_breaker().state();
    let dir_cb = gw.directory_circuit_breaker().state();
    let pres_cb = gw.presence_circuit_breaker().state();
    let auth_cb = gw.auth_circuit_breaker().state();

    let code = if msg_cb == CircuitState::Open {
        StatusCode::SERVICE_UNAVAILABLE
    } else {
        StatusCode::OK
    };

    (
        code,
        Json(serde_json::json!({
            "hotpath_ready": msg_cb != CircuitState::Open,
            "circuits": {
                "messaging_svc": msg_cb.as_str(),
                "auth_vault_svc": auth_cb.as_str(),
                "user_directory_svc": dir_cb.as_str(),
                "presence_receipts_svc": pres_cb.as_str(),
            },
            "absorbed_sidecar_failures": gw.absorbed_sidecar_failures(),
            "zero_trust_intrusions_blocked": gw.zero_trust_intrusions_blocked(),
        })),
    )
}

pub async fn api_prometheus_metrics(State(state): State<Arc<GatewayState>>) -> impl IntoResponse {
    let body = state
        .gateway
        .render_prometheus_metrics(state.disk_storage.as_deref());
    (
        StatusCode::OK,
        [(
            axum::http::header::CONTENT_TYPE,
            "text/plain; version=0.0.4; charset=utf-8",
        )],
        body,
    )
}

pub async fn api_status_overview(State(state): State<Arc<GatewayState>>) -> impl IntoResponse {
    let gw = &state.gateway;
    let auth_down = state.auth_down.load(Ordering::Relaxed);
    let dir_down = state.directory_down.load(Ordering::Relaxed);
    let pres_down = state.presence_down.load(Ordering::Relaxed);

    let msg_cb = gw.messaging_circuit_breaker();
    let auth_cb = gw.auth_circuit_breaker();
    let dir_cb = gw.directory_circuit_breaker();
    let pres_cb = gw.presence_circuit_breaker();

    let (l1_hits, l2_reads, disk_commits, records_written) =
        state.disk_storage.as_ref().map_or((0, 0, 0, 0), |s| {
            let m = s.metrics();
            (
                m.l1_cache_hits,
                m.l2_disk_reads,
                m.disk_group_commits,
                m.disk_records_written,
            )
        });

    let total_auto_heals = msg_cb.auto_heal_count()
        + auth_cb.auto_heal_count()
        + dir_cb.auto_heal_count()
        + pres_cb.auto_heal_count();

    let overall_status = if auth_down || dir_down || pres_down {
        "PARTIAL_SIDECAR_OUTAGE_HOTPATH_OK"
    } else {
        "OPERATIONAL"
    };

    let services = serde_json::json!([
        {
            "id": "edge-gateway",
            "name": "edge-gateway (:8080)",
            "tier_label": "CRITICAL ENTRY",
            "is_critical_hotpath": true,
            "description": "Периметровый шлюз, WebSocket-мультиплексор, AutonomousTokenVerifier и Rate-Limiter",
            "protocol": "Axum HTTP/1.1 + WebSocket /ws",
            "operational": true,
            "circuit_state": "CLOSED",
            "circuit_trips": 0,
            "circuit_heals": 0,
            "can_toggle_chaos": false,
            "chaos_key": ""
        },
        {
            "id": "messaging-svc",
            "name": "messaging-svc (:50051)",
            "tier_label": "HOT-PATH CORE",
            "is_critical_hotpath": true,
            "description": "Маршрутизация E2EE конвертов, идемпотентная дедупликация и курсорная история UUIDv7",
            "protocol": "Zero-Trust TCP RPC (XChaCha20-Poly1305 + Ed25519)",
            "operational": msg_cb.state() != CircuitState::Open,
            "circuit_state": msg_cb.state().as_str(),
            "circuit_trips": msg_cb.trip_count(),
            "circuit_heals": msg_cb.auto_heal_count(),
            "can_toggle_chaos": false,
            "chaos_key": ""
        },
        {
            "id": "cryptox-storage",
            "name": "cryptox-storage (redb SSD)",
            "tier_label": "ENCRYPTED STORAGE",
            "is_critical_hotpath": true,
            "description": "ACID B+Tree хранилище с шифрованием AES-256-GCM и слепым индексом BLAKE3",
            "protocol": "L1 DashMap RAM + L2 redb AES-256-GCM",
            "operational": true,
            "circuit_state": "CLOSED",
            "circuit_trips": 0,
            "circuit_heals": 0,
            "can_toggle_chaos": false,
            "chaos_key": ""
        },
        {
            "id": "auth-vault-svc",
            "name": "auth-vault-svc (:50052)",
            "tier_label": "BULKHEAD SIDECAR",
            "is_critical_hotpath": false,
            "description": "Zero-Knowledge регистрация, одноразовые челленджи входа и облачный сейф ключей Argon2id",
            "protocol": "Zero-Trust TCP RPC • Isolated Bulkhead",
            "operational": !auth_down,
            "circuit_state": auth_cb.state().as_str(),
            "circuit_trips": auth_cb.trip_count(),
            "circuit_heals": auth_cb.auto_heal_count(),
            "can_toggle_chaos": true,
            "chaos_key": "auth"
        },
        {
            "id": "user-directory-svc",
            "name": "user-directory-svc (:50053)",
            "tier_label": "BULKHEAD SIDECAR",
            "is_critical_hotpath": false,
            "description": "Поиск коллег по @username на 100 000 сотрудников и цепочка Key Transparency BLAKE3",
            "protocol": "Zero-Trust TCP RPC • Isolated Bulkhead",
            "operational": !dir_down,
            "circuit_state": dir_cb.state().as_str(),
            "circuit_trips": dir_cb.trip_count(),
            "circuit_heals": dir_cb.auto_heal_count(),
            "can_toggle_chaos": true,
            "chaos_key": "directory"
        },
        {
            "id": "presence-receipts-svc",
            "name": "presence-receipts-svc (:50054)",
            "tier_label": "BULKHEAD SIDECAR",
            "is_critical_hotpath": false,
            "description": "Онлайн-статусы и коалесцирующие галочки прочтения (Discord Read States Architecture)",
            "protocol": "Zero-Trust TCP RPC • Isolated Bulkhead",
            "operational": !pres_down,
            "circuit_state": pres_cb.state().as_str(),
            "circuit_trips": pres_cb.trip_count(),
            "circuit_heals": pres_cb.auto_heal_count(),
            "can_toggle_chaos": true,
            "chaos_key": "presence"
        }
    ]);

    (
        StatusCode::OK,
        Json(serde_json::json!({
            "overall_status": overall_status,
            "services": services,
            "metrics": {
                "hotpath_messages_routed": gw.hotpath_messages_routed(),
                "absorbed_sidecar_failures": gw.absorbed_sidecar_failures(),
                "zero_trust_intrusions_blocked": gw.zero_trust_intrusions_blocked(),
                "rate_limited_requests_blocked": gw.rate_limited_requests_blocked(),
                "total_circuit_auto_heals": total_auto_heals,
                "storage_l1_hits": l1_hits,
                "storage_l2_reads": l2_reads,
                "storage_disk_commits": disk_commits,
                "storage_records_written": records_written,
            }
        })),
    )
}

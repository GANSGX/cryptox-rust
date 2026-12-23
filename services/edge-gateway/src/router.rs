//! Маршруты HTTP и запуск сервера.

use crate::{
    client_wire_auth::api_client_wire_protobuf, diagnostics, json_api, json_auth_api,
    ops::purge_stale_uploads, rpc_api::api_protobuf_rpc, session_auth::api_auth_logout,
    state::GatewayState, status_api, web_pages, ws_gateway::ws_upgrade_handler,
};
use axum::{
    Router,
    extract::DefaultBodyLimit,
    http::StatusCode,
    middleware,
    routing::{get, post},
};
use std::{
    future::Future,
    net::SocketAddr,
    sync::{Arc, Weak},
    time::Duration,
};
use tokio::net::TcpListener;
use tower_http::{compression::CompressionLayer, timeout::TimeoutLayer};

/// Самый большой запрос: фрагмент медиа 128 КБ с описанием.
const MAX_BODY_BYTES: usize = 256 * 1024;
const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);
const MAINTENANCE_INTERVAL: Duration = Duration::from_secs(600);
/// Открытые сокеты сами не закрываются, поэтому после сигнала остановки ждем ограниченное время.
const SHUTDOWN_GRACE: Duration = Duration::from_secs(10);

pub fn build_app_router(state: Arc<GatewayState>) -> Router {
    let pages = Router::new()
        .route("/", get(web_pages::serve_messenger))
        .route("/auth", get(web_pages::serve_messenger))
        .route("/status", get(web_pages::serve_status))
        .layer(CompressionLayer::new());

    let mut router = Router::new()
        .merge(pages)
        .route("/ws", get(ws_upgrade_handler))
        .route("/healthz", get(status_api::api_healthz))
        .route("/readyz", get(status_api::api_readyz))
        .route("/metrics", get(status_api::api_prometheus_metrics))
        .route("/rpc/v1/client-wire", post(api_client_wire_protobuf))
        .route("/api/status/overview", get(status_api::api_status_overview))
        .route("/api/state", get(json_api::api_get_state))
        .route("/api/register", post(json_auth_api::api_register_user))
        .route("/api/auth/login", post(json_auth_api::api_auth_login))
        .route("/api/auth/logout", post(api_auth_logout))
        .route(
            "/api/auth/recover-password",
            post(json_auth_api::api_auth_recover_password),
        )
        .route(
            "/api/cloud-sync-new-device",
            post(json_api::api_cloud_sync_new_device),
        )
        .route("/api/search", get(json_api::api_search_users))
        .route("/api/chat/send", post(json_api::api_send_message))
        .route("/api/chat/history", get(json_api::api_chat_history))
        .route("/api/chat/mark-read", post(json_api::api_mark_chat_read));

    if state.diagnostics {
        router = router
            .route("/rpc/v1/protobuf", post(api_protobuf_rpc))
            .route(
                "/api/status/probe-hotpath",
                post(diagnostics::api_status_probe_hotpath),
            )
            .route(
                "/api/status/simulate-attack",
                post(diagnostics::api_status_simulate_attack),
            )
            .route("/api/chaos/toggle", post(diagnostics::api_chaos_toggle));
    }

    router
        .layer(DefaultBodyLimit::max(MAX_BODY_BYTES))
        .layer(TimeoutLayer::with_status_code(
            StatusCode::REQUEST_TIMEOUT,
            REQUEST_TIMEOUT,
        ))
        .layer(middleware::from_fn(web_pages::security_headers))
        .with_state(state)
}

/// Убирает просроченные сессии, вызовы входа и брошенные загрузки.
/// Слабая ссылка: сама уборка не должна удерживать состояние и файл базы открытыми.
async fn run_maintenance(state: Weak<GatewayState>) {
    let mut tick = tokio::time::interval(MAINTENANCE_INTERVAL);
    loop {
        tick.tick().await;
        let Some(state) = state.upgrade() else {
            return;
        };
        let done = crate::ops::run_blocking(&state, |state| {
            let now_ms = GatewayState::now_ms();
            state.sessions.purge_expired(now_ms);
            let _ = state
                .gateway
                .auth_service()
                .prune_expired_challenges(now_ms);
            purge_stale_uploads(state);
        });
        if done.await.is_err() {
            tracing::error!("фоновая уборка прервана");
        }
    }
}

/// Обслуживает запросы до завершения `shutdown`.
pub async fn serve(
    listener: TcpListener,
    state: Arc<GatewayState>,
    shutdown: impl Future<Output = ()> + Send + 'static,
) -> std::io::Result<()> {
    let maintenance = tokio::spawn(run_maintenance(Arc::downgrade(&state)));
    let app = build_app_router(state).into_make_service_with_connect_info::<SocketAddr>();
    let (stop_tx, stop_rx) = tokio::sync::oneshot::channel::<()>();
    let server = axum::serve(listener, app).with_graceful_shutdown(async move {
        shutdown.await;
        let _ = stop_tx.send(());
    });
    let result = tokio::select! {
        result = async { server.await } => result,
        () = async {
            let _ = stop_rx.await;
            tokio::time::sleep(SHUTDOWN_GRACE).await;
        } => Ok(()),
    };
    maintenance.abort();
    result
}

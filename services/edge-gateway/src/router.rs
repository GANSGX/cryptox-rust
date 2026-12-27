//! Маршруты HTTP и запуск сервера.

use crate::{
    backups::Backups,
    client_wire_auth::api_client_wire_protobuf,
    diagnostics,
    key_log_api::api_key_log_audit,
    ops::purge_stale_uploads,
    rpc_api::api_protobuf_rpc,
    session_auth::{api_auth_logout, is_same_origin},
    state::GatewayState,
    status_api, web_pages,
    ws_gateway::ws_upgrade_handler,
};
use axum::{
    Router,
    extract::{DefaultBodyLimit, State},
    http::{HeaderMap, StatusCode},
    middleware,
    routing::{get, post},
};
use embedded_page::only_own_hosts;
use std::{
    future::Future,
    net::SocketAddr,
    sync::{Arc, Weak},
    time::Duration,
};
use tokio::net::TcpListener;
use tower_http::{compression::CompressionLayer, timeout::TimeoutLayer};

/// Самый большой запрос: личные данные аккаунта или фрагмент файла.
const MAX_BODY_BYTES: usize = 256 * 1024;
const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);
const MAINTENANCE_INTERVAL: Duration = Duration::from_secs(600);
/// Открытые сокеты сами не закрываются, поэтому после сигнала остановки ждем ограниченное время.
const SHUTDOWN_GRACE: Duration = Duration::from_secs(10);

/// Внутренний адрес: состояние узла и метрики. Наружу его открывать нельзя.
fn admin_router(state: Arc<GatewayState>) -> Router {
    let mut router = Router::new()
        .route("/healthz", get(status_api::api_healthz))
        .route("/readyz", get(status_api::api_readyz))
        .route("/metrics", get(status_api::api_prometheus_metrics))
        .route("/backup", post(api_backup_now));
    if state.diagnostics {
        router = router
            .route("/rpc/v1/protobuf", post(api_protobuf_rpc))
            .route(
                "/api/status/simulate-attack",
                post(diagnostics::api_status_simulate_attack),
            )
            .route("/api/chaos/toggle", post(diagnostics::api_chaos_toggle));
    }
    let own = middleware::from_fn_with_state(state.admin_hosts.clone(), only_own_hosts);
    with_common_layers(router, state).layer(own)
}

fn public_router(state: Arc<GatewayState>) -> Router {
    let pages = Router::new()
        .route("/", get(web_pages::serve_messenger))
        .route("/auth", get(web_pages::serve_messenger))
        .route("/e2ee.wasm", get(web_pages::serve_e2ee_module))
        .layer(CompressionLayer::new());
    let router = Router::new()
        .merge(pages)
        .route("/ws", get(ws_upgrade_handler))
        .route("/healthz", get(status_api::api_healthz))
        .route("/rpc/v1/client-wire", post(api_client_wire_protobuf))
        .route("/api/auth/logout", post(api_auth_logout))
        .route("/key-log/audit/{epoch}", get(api_key_log_audit));
    with_common_layers(router, state)
}

fn with_common_layers(router: Router<Arc<GatewayState>>, state: Arc<GatewayState>) -> Router {
    router
        .layer(DefaultBodyLimit::max(MAX_BODY_BYTES))
        .layer(TimeoutLayer::with_status_code(
            StatusCode::REQUEST_TIMEOUT,
            REQUEST_TIMEOUT,
        ))
        .layer(middleware::from_fn_with_state(
            Arc::clone(&state),
            web_pages::security_headers,
        ))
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
            state.purge_expired(now_ms);
            purge_stale_uploads(state, now_ms);
        });
        if done.await.is_err() {
            tracing::error!("фоновая уборка прервана");
        }
    }
}

/// Снимает резервные копии по расписанию.
async fn run_backups(state: Weak<GatewayState>, backups: Arc<Backups>) {
    let mut tick = tokio::time::interval(MAINTENANCE_INTERVAL);
    loop {
        tick.tick().await;
        let Some(state) = state.upgrade() else {
            return;
        };
        if backups.is_due(GatewayState::now_ms()) {
            make_backup(&state, Arc::clone(&backups)).await;
        }
    }
}

async fn make_backup(state: &Arc<GatewayState>, backups: Arc<Backups>) {
    let done =
        crate::ops::run_blocking(state, move |state| backups.run(&state.storage, &state.disk))
            .await;
    if let Err(e) = done.and_then(|result| result.map(|_| ())) {
        tracing::error!(error = %e, "резервная копия не снята");
    }
}

/// `POST /backup`: копия вне расписания, например перед обновлением. Результат виден в журнале
/// сервера и в метрике `cryptox_last_backup_timestamp_seconds`.
async fn api_backup_now(State(state): State<Arc<GatewayState>>, headers: HeaderMap) -> StatusCode {
    if !is_same_origin(&headers) {
        return StatusCode::FORBIDDEN;
    }
    let Some(backups) = state.backups.clone() else {
        return StatusCode::NOT_FOUND;
    };
    tokio::spawn(async move { make_backup(&state, backups).await });
    StatusCode::ACCEPTED
}

/// Прерывает копирование, когда сервер останавливается.
struct StopBackups(Option<Arc<Backups>>);

impl Drop for StopBackups {
    fn drop(&mut self) {
        if let Some(backups) = &self.0 {
            backups.stop();
        }
    }
}

/// Обслуживает запросы до завершения `shutdown`. `admin`: внутренний адрес, если он нужен.
pub async fn serve(
    listener: TcpListener,
    admin: Option<TcpListener>,
    state: Arc<GatewayState>,
    shutdown: impl Future<Output = ()> + Send + 'static,
) -> std::io::Result<()> {
    let maintenance = tokio::spawn(run_maintenance(Arc::downgrade(&state)));
    let _stop_backups = StopBackups(state.backups.clone());
    if let Some(backups) = state.backups.clone() {
        tokio::spawn(run_backups(Arc::downgrade(&state), backups));
    }
    let admin_app = admin_router(Arc::clone(&state));
    // Не отдельная задача: вместе с сервером остановится и отпустит базу
    let admin = async move {
        if let Some(listener) = admin
            && let Err(e) = axum::serve(listener, admin_app).await
        {
            tracing::error!(error = %e, "внутренний адрес остановлен");
        }
        std::future::pending::<()>().await;
    };
    let app = public_router(state).into_make_service_with_connect_info::<SocketAddr>();
    let (stop_tx, stop_rx) = tokio::sync::oneshot::channel::<()>();
    let server = axum::serve(listener, app).with_graceful_shutdown(async move {
        shutdown.await;
        let _ = stop_tx.send(());
    });
    let result = tokio::select! {
        result = async { server.await } => result,
        () = admin => Ok(()),
        () = async {
            let _ = stop_rx.await;
            tokio::time::sleep(SHUTDOWN_GRACE).await;
        } => Ok(()),
    };
    maintenance.abort();
    result
}

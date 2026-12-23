//! Сервер мессенджера: HTTP, WebSocket, все сервисы и зашифрованная база в одном процессе.
//!
//! Настраивается переменными `CRYPTOX_*`, их список в README.

use auth_vault_svc::AuthVaultService;
use edge_gateway::{EdgeGateway, config::ServerConfig, router::serve, state::GatewayState};
use messaging_svc::MessagingService;
use presence_receipts_svc::PresenceReceiptsService;
use std::sync::Arc;
use tracing_subscriber::EnvFilter;
use user_directory_svc::UserDirectoryService;

async fn shutdown_signal() {
    let ctrl_c = async {
        if tokio::signal::ctrl_c().await.is_err() {
            std::future::pending::<()>().await;
        }
    };
    #[cfg(unix)]
    let terminate = async {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut signal) => {
                signal.recv().await;
            }
            Err(_) => std::future::pending().await,
        }
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();
    tokio::select! {
        () = ctrl_c => {}
        () = terminate => {}
    }
    tracing::info!("останавливаюсь");
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();
    let ServerConfig { bind, options } = ServerConfig::load(|name| std::env::var(name).ok())?;
    if options.demo_accounts {
        tracing::warn!("включены демо-аккаунты с общеизвестным паролем, только для разработки");
    }
    if options.diagnostics {
        tracing::warn!("включена имитация сбоев, только для разработки");
    }

    let auth = Arc::new(AuthVaultService::new());
    let verifier = auth.export_autonomous_verifier();
    let gateway = Arc::new(EdgeGateway::new(
        auth,
        Arc::new(UserDirectoryService::new(verifier.clone())),
        Arc::new(PresenceReceiptsService::new(verifier.clone())),
        Arc::new(MessagingService::new(verifier)),
    ));
    let state = GatewayState::new(gateway, options)?;

    let listener = tokio::net::TcpListener::bind(bind).await?;
    tracing::info!("сервер запущен: http://{bind}");
    serve(listener, state, shutdown_signal()).await?;
    Ok(())
}

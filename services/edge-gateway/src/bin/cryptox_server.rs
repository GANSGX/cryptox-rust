//! Сервер мессенджера: HTTP, WebSocket, все сервисы и зашифрованная база в одном процессе.
//!
//! Настраивается переменными `CRYPTOX_*`, их список в README.

use auth_vault_svc::AuthVaultService;
use edge_gateway::{
    EdgeGateway, admin_commands,
    config::{DataPaths, ServerConfig},
    router::serve,
    state::GatewayState,
};
use messaging_svc::MessagingService;
use presence_receipts_svc::PresenceReceiptsService;
use std::{process::ExitCode, sync::Arc};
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
async fn main() -> ExitCode {
    match run().await {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}

async fn run() -> Result<(), Box<dyn std::error::Error>> {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();
    let env = |name: &str| std::env::var(name).ok();
    let args: Vec<String> = std::env::args().skip(1).collect();
    if !args.is_empty() {
        println!("{}", admin_commands::run(&args, &DataPaths::load(env))?);
        return Ok(());
    }
    let ServerConfig {
        bind,
        admin_bind,
        options,
    } = ServerConfig::load(env)?;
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
    let admin = match admin_bind {
        Some(addr) => {
            if !addr.ip().is_loopback() {
                tracing::warn!("внутренний адрес {addr} должен быть закрыт от интернета");
            }
            let admin = tokio::net::TcpListener::bind(addr).await?;
            tracing::info!("статус и метрики: http://{addr}/status");
            Some(admin)
        }
        None => None,
    };
    serve(listener, admin, state, shutdown_signal()).await?;
    Ok(())
}

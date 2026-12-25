//! Запуск наблюдения. Настройки в README, раздел «Наблюдение».

use std::process::ExitCode;
use tokio::net::TcpListener;
use tracing_subscriber::EnvFilter;
use watch_svc::{api, config::Config, watcher::Watcher};

type Fatal = Box<dyn std::error::Error + Send + Sync>;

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

async fn run() -> Result<(), Fatal> {
    let level = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    tracing_subscriber::fmt().with_env_filter(level).init();
    let config = Config::load(|name| std::env::var(name).ok())?;
    let (public, admin) = (config.public_bind, config.admin_bind);
    let watcher = Watcher::new(config)?;
    let public = TcpListener::bind(public).await?;
    let admin = TcpListener::bind(admin).await?;
    tracing::info!("статус для всех: http://{}", public.local_addr()?);
    tracing::info!("дашборд: http://{}", admin.local_addr()?);
    if !admin.local_addr()?.ip().is_loopback() {
        tracing::warn!("дашборд должен быть закрыт от интернета");
    }
    tokio::spawn(watcher.clone().run());
    tokio::select! {
        done = axum::serve(public, api::public_router(watcher.clone())) => done?,
        done = axum::serve(admin, api::admin_router(watcher)) => done?,
        // Терять нечего: история записывается каждую минуту
        done = tokio::signal::ctrl_c() => done?,
    }
    Ok(())
}

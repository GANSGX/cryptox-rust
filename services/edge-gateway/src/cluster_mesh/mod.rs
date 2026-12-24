//! `cluster_mesh` — Сетевой транспорт Zero-Trust RPC между микросервисами по TCP (`tokio::net::TcpListener`),
//! 3-фазный автоматический предохранитель (`CircuitBreaker`: `Closed -> Open -> HalfOpen -> Closed`)
//! и экспортер метрик `Prometheus / OpenTelemetry`.
//!
//! `cryptox_server` узлы по TCP не запускает: сервисы работают в одном процессе. Оттуда берутся
//! предохранитель и выполнение команд, а связь между узлами проверяется тестами.
//!
//! ### Архитектурные гарантии:
//! 1. **Zero-Trust Internal Mesh (NIST SP 800-207):**
//!    Каждый RPC-пакет между `edge-gateway` и внутренними портами микросервисов (`messaging-svc`,
//!    `auth-vault-svc`, `user-directory-svc`, `presence-receipts-svc`) шифруется на `XChaCha20-Poly1305`
//!    с привязкой контекста (`AAD`) и подписывается ключом узла `Ed25519`.
//!    Попытка хакера из внутренней сети дата-центра подключиться к порту микросервиса без ключа узла
//!    или повторить перехваченный TCP-фрейм (`Replay Attack`) мгновенно блокируется.
//! 2. **3-State Auto-Healing Circuit Breaker (`Closed -> Open -> HalfOpen -> Closed`):**
//!    - При `N` сетевых сбоях подряд предохранитель автоматически переходит в `Open` и отсекает запросы
//!      за `< 50 нс` (Fail-Fast без зависания потоков на мертвых TCP-сокетах).
//!    - Через `recovery_cooldown_ms` предохранитель автоматически переходит в `HalfOpen`, пропускает
//!      1 пробный TCP-запрос и при успехе **сам замыкается обратно в `Closed` (Self-Healing)**.

mod circuit_breaker;
mod commands;
mod secure_frame;
mod tcp_cluster;
mod transport;

pub use circuit_breaker::{CircuitBreaker, CircuitState};
pub(crate) use commands::execute_command;
pub use commands::{InternalRpcCommand, InternalRpcResponse};
pub use secure_frame::{ZeroTrustClusterKeys, ZeroTrustRpcFrame};
pub use tcp_cluster::{DistributedRpcCluster, MicroserviceTcpNode};

use thiserror::Error;

/// Максимальный размер одного бинарного RPC-фрейма по внутренней сети (128 КиБ — защита от OOM DoS).
pub const MAX_RPC_FRAME_BYTES: usize = 131_072;

/// Максимально допустимый рассинхрон часов между узлами кластера (60 секунд).
pub const MAX_RPC_CLOCK_SKEW_MS: u64 = 60_000;

/// Максимальный размер кэша `request_id` для защиты от Replay-атак внутри дата-центра.
pub const MAX_RPC_REPLAY_CACHE_ENTRIES: usize = 100_000;

#[derive(Debug, Error, PartialEq, Eq, Clone)]
pub enum RpcMeshError {
    #[error("предохранитель микросервиса '{0}' разомкнут (Circuit Breaker is OPEN — Fail-Fast)")]
    CircuitBreakerOpen(&'static str),

    #[error("нарушение Zero-Trust аутентификации узла кластера (отказ подписи Ed25519 или AEAD)")]
    ZeroTrustAuthFailed,

    #[error("заблокирована Replay-атака или рассинхрон часов во внутреннем RPC-пакете")]
    ReplayOrClockSkewDetected,

    #[error("превышен максимальный размер внутреннего RPC-фрейма ({size} > {max})")]
    FrameTooLarge { size: usize, max: usize },

    #[error("сетевой сбой или таймаут TCP-узла '{service}': {reason}")]
    NetworkTransportError {
        service: &'static str,
        reason: String,
    },

    #[error("ошибка бизнес-логики удаленного микросервиса: {0}")]
    RemoteServiceError(String),
}

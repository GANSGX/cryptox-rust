//! `edge-gateway` — Сетевой щит и точка входа клиентов с жесткой изоляцией отказов (Bulkhead Pattern).
//!
//! Главный архитектурный инвариант (`.agents/rules/02-services-and-isolation.md`):
//! - **Hot Path (Критический контур чатов):** `send_wire_envelope`, `fetch_history_wire`, `subscribe_realtime`
//!   идут напрямую через `AutonomousTokenVerifier` и `MessagingService`.
//! - Второстепенные сервисы (`auth-vault-svc`, `user-directory-svc`, `presence-receipts-svc`)
//!   изолированы предохранителями (`Circuit Breaker / Non-Blocking Sidecar`).
//! - Даже если одновременно упадут **ВСЕ ТРИ** второстепенных сервиса (`auth-vault-svc` DOWN,
//!   `user-directory-svc` DOWN, `presence-receipts-svc` DOWN), все активные сотрудники продолжают
//!   обмениваться сообщениями в риалтайме и синхронизировать историю чатов через `edge-gateway`!

pub mod admin_commands;
pub mod backups;
mod client_wire_auth;
pub mod cluster_mesh;
pub mod config;
mod cookies;
mod device_cookie;
mod diagnostics;
mod disk_space;
mod event_hub;
mod gateway;
pub mod hex;
mod key_file_access;
mod key_log_api;
mod limits;
mod metrics;
mod ops;
pub mod places;
mod rate_limit;
pub mod router;
mod rpc_api;
pub mod secrets;
mod session_auth;
mod session_registry;
pub mod state;
mod status_api;
pub mod telemetry;
mod visit;
mod web_pages;
mod ws_gateway;

pub use gateway::*;

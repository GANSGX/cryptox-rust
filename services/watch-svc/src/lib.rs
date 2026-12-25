//! Наблюдение за CryptoX. Работает отдельным процессом: упавший мессенджер не смог бы сообщить
//! о своем падении.
//!
//! Наружу открыта только страница статуса. Дашборд с журналом живет на внутреннем адресе.

pub mod advice;
pub mod api;
pub mod charts;
pub mod config;
pub mod history;
pub mod http;
pub mod incidents;
pub mod journal;
pub mod machine;
pub mod pages;
pub mod problems;
pub mod samples;
pub mod services;
pub mod telegram;
pub mod traces;
pub mod watcher;

use std::time::{SystemTime, UNIX_EPOCH};

pub const MINUTE_MS: u64 = 60_000;
pub const HOUR_MS: u64 = 60 * MINUTE_MS;
pub const DAY_MS: u64 = 24 * HOUR_MS;

#[must_use]
pub fn now_ms() -> u64 {
    let elapsed = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX)
}

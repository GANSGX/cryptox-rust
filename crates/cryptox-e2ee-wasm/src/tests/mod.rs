//! Мост проходит тем же путем, что и страница: данные только байтами.

#![allow(clippy::unwrap_used)]

mod account;
mod chat;
mod key_log;

use crate::{Account, auth::create_account};
use cryptox_proto::TenantId;

const NOW: f64 = 1_790_000_000_000.0;
const NOW_MS: u64 = 1_790_000_000_000;

fn tenant() -> TenantId {
    TenantId::from_parts(NOW_MS, [7; 10])
}

fn person(name: &str) -> Account {
    create_account(tenant().as_bytes(), name, NOW).unwrap()
}

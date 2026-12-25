//! Открытый журнал ключей (key transparency).
//!
//! Сервер мог бы выдать собеседнику подмененные ключи. Чтобы это не осталось незамеченным,
//! каждая версия ключей каждого человека записана в журнал:
//!
//! - Каталог ключей: дерево `akd`, на котором работает такой же журнал WhatsApp. Имена в нем
//!   скрыты, а про каждого человека доказуемо, какие ключи за ним числятся.
//! - Каждое состояние каталога становится листом второго дерева (RFC 6962), его корень подписан.
//!   Оно коротко доказывает, что прошлое журнала не переписали.
//!
//! Приложение проверяет ключи собеседника при знакомстве, сверяет записи о самом себе и
//! сравнивает свой журнал с тем, который видят собеседники. Контролёр проверяет, что
//! каталог только дополняется.

mod audit;
mod checkpoints;
mod error;
mod head;
mod restores;
mod watcher;

pub use audit::{AuditedLog, verify_audit};
pub use error::KeyLogError;
pub use head::{LogTree, TreeLeaf, verify_head};
pub use restores::{
    CLOCK_SLACK_MS, FIRST_GENERATION, MIN_RESTORE_GAP_MS, new_restores, verify_restores,
};
pub use watcher::{KeyLogWatcher, Subject};

/// Настройки дерева каталога, общие для сервера и проверяющих.
pub type LogConfig = akd_core::WhatsAppV1Configuration;

/// Под этим именем ключи человека лежат в журнале.
#[must_use]
pub fn log_label(tenant_id: &[u8], username: &str) -> Vec<u8> {
    let mut label = Vec::new();
    cryptox_proto::push_field(&mut label, tenant_id);
    cryptox_proto::push_field(&mut label, username.as_bytes());
    label
}

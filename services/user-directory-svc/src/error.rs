//! Ошибки каталога.

use auth_vault_svc::AuthVaultError;
use cryptox_core::CryptoError;
use cryptox_proto::ProtoError;
use thiserror::Error;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum DirectoryError {
    #[error("ошибка протокола: {0}")]
    Proto(#[from] ProtoError),

    #[error("криптографическая ошибка пакета ключей: {0}")]
    Crypto(#[from] CryptoError),

    #[error("ошибка авторизации токена: {0}")]
    Auth(#[from] AuthVaultError),

    #[error("сервис user-directory-svc временно недоступен (Simulated Outage)")]
    ServiceUnavailable,

    #[error("некорректный формат @username или поискового префикса")]
    InvalidUsername,

    #[error("конфликт @username: данный юзернейм уже занят другим сотрудником организации")]
    UsernameConflict,

    #[error("сотрудник не найден в каталоге организации")]
    UserNotFound,

    #[error("нарушение изоляции организации или владельца ключа (Unauthorized)")]
    UnauthorizedKeyPublish,

    #[error(
        "атака отката версии ключа (Key Downgrade Attack): текущая версия {current}, попытка {attempted}"
    )]
    KeyVersionRollback { current: u64, attempted: u64 },

    #[error(
        "попытка подмены корневого ключа подписи Ed25519 без авторизованной ротации (MITM Blocked)"
    )]
    IdentitySigningKeySubstitution,
}

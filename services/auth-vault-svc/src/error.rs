//! Ошибки сервиса.

use cryptox_core::CryptoError;
use cryptox_proto::ProtoError;
use thiserror::Error;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum AuthVaultError {
    #[error("ошибка протокола: {0}")]
    Proto(#[from] ProtoError),

    #[error("криптографическая ошибка: {0}")]
    Crypto(#[from] CryptoError),

    #[error("сервис auth-vault-svc временно недоступен (Simulated Outage / Circuit Open)")]
    ServiceUnavailable,

    #[error("некорректный формат @username (разрешены 3..=32 символа a-z, 0-9, _)")]
    InvalidUsernameFormat,

    #[error("сотрудник с таким @username или UserId уже зарегистрирован в компании")]
    UserAlreadyExists,

    #[error("сотрудник не найден в организации")]
    UserNotFound,

    #[error("одноразовый челлендж входа не найден или уже был использован (Replay Attack Blocked)")]
    ChallengeNotFoundOrReplayed,

    #[error("срок действия челленджа входа истек")]
    ChallengeExpired,

    #[error("превышен лимит параллельных челленджей входа (Challenge Flood DoS Protection)")]
    TooManyPendingChallenges,

    #[error(
        "аккаунт временно заблокирован из-за серии неудачных попыток входа (Brute-Force Lockout до {locked_until_ms})"
    )]
    AccountTemporarilyLocked { locked_until_ms: u64 },

    #[error("неверная криптографическая подпись пароля или токена (Invalid Credentials)")]
    InvalidCredentials,

    #[error("срок действия сессионного токена истек")]
    TokenExpired,

    #[error("сессия или аккаунт сотрудника отозваны (Instant Offboarding / Revoked)")]
    SessionRevoked,

    #[error("нарушение изоляции компании или владельца сейфа (Unauthorized Access)")]
    UnauthorizedAccess,

    #[error(
        "атака отката версии облачного сейфа заблокирована: текущая версия {current}, попытка записать {attempted}"
    )]
    VaultVersionRollback { current: u64, attempted: u64 },
}

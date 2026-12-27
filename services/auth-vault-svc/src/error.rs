//! Ошибки сервиса.

use cryptox_e2ee::E2eeError;
use cryptox_proto::ProtoError;
use thiserror::Error;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum AuthVaultError {
    #[error("ошибка протокола: {0}")]
    Proto(#[from] ProtoError),

    #[error("ключи аккаунта не приняты: {0}")]
    Keys(#[from] E2eeError),

    #[error("сервис входа временно недоступен")]
    ServiceUnavailable,

    #[error("имя пользователя: от 3 до 32 символов a-z, 0-9 и _")]
    InvalidUsernameFormat,

    #[error("такой пользователь уже зарегистрирован")]
    UserAlreadyExists,

    #[error("пользователь не найден")]
    UserNotFound,

    #[error("вход не начат, уже завершен или устарел")]
    LoginNotFound,

    #[error("слишком много незавершенных входов")]
    TooManyPendingLogins,

    #[error("слишком много попыток входа, повторите после {locked_until_ms}")]
    AccountTemporarilyLocked { locked_until_ms: u64 },

    #[error("неверный пароль, подпись или сообщение входа")]
    InvalidCredentials,

    #[error("срок действия токена истек")]
    TokenExpired,

    #[error("доступ пользователя отозван")]
    SessionRevoked,

    #[error("секрет сервера для входа поврежден")]
    CorruptSetup,
}

impl AuthVaultError {
    /// Виноват сервер, а не запрос. Испорченный запрос может прислать кто угодно, и сбоем
    /// он не считается: иначе посторонний нарисовал бы аварию на странице статуса.
    #[must_use]
    pub const fn is_server_fault(&self) -> bool {
        matches!(
            self,
            Self::ServiceUnavailable | Self::TooManyPendingLogins | Self::CorruptSetup
        )
    }
}

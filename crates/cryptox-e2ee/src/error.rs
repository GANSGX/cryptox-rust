use thiserror::Error;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum E2eeError {
    #[error("сообщение повреждено или предназначено не этому устройству")]
    Undecryptable,

    #[error("ключи собеседника не прошли проверку")]
    UntrustedKeyPackage,

    #[error("чат не найден на этом устройстве")]
    UnknownChat,

    #[error("сохраненное состояние повреждено")]
    CorruptState,

    #[error("недопустимые данные: {0}")]
    InvalidInput(&'static str),

    #[error("сбой криптографии: {0}")]
    Crypto(String),
}

/// Сбой, который не зависит от чужих данных: подробности нужны для отладки.
pub(crate) fn crypto(err: impl std::fmt::Display) -> E2eeError {
    E2eeError::Crypto(err.to_string())
}

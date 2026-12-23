use thiserror::Error;

/// Любая из этих ошибок значит, что сервер не смог доказать свою честность.
#[derive(Clone, Copy, Debug, Error, PartialEq, Eq)]
pub enum KeyLogError {
    #[error("ответ журнала ключей поврежден")]
    Malformed,

    #[error("журнал ключей подписан чужим ключом")]
    WrongSigner,

    #[error("прошлое журнала ключей переписано")]
    Rewritten,

    #[error("ключи не совпадают с журналом")]
    KeysMismatch,
}

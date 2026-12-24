use cryptox_proto::ProtoError;
use thiserror::Error;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum E2eeError {
    #[error("сообщение повреждено или зашифровано другим ключом")]
    Undecryptable,

    #[error("ключи не прошли проверку")]
    UntrustedKeys,

    #[error("подпись отправителя неверна")]
    BadSignature,

    #[error("Неверный логин или пароль")]
    WrongCredential,

    #[error("Пароль: только латиница, цифры и знаки")]
    PasswordNotLatin,

    #[error("недопустимые данные: {0}")]
    InvalidInput(&'static str),

    #[error("ошибка протокола: {0}")]
    Proto(#[from] ProtoError),

    #[error("внутренний сбой шифрования")]
    Internal,
}

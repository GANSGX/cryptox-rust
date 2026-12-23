//! Ошибки протокола.

use thiserror::Error;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum ProtoError {
    #[error("некорректная длина UUID байтов: ожидалось 16, получено {0}")]
    InvalidUuidLength(usize),

    #[error(
        "нарушен стандарт RFC 9562 UUIDv7 или таймстемп из будущего (Future Timestamp Poisoning): {0}"
    )]
    InvalidUuidV7OrTimestamp(&'static str),

    #[error("превышен максимальный размер бинарного пакета: {size} > {max}")]
    PayloadTooLarge { size: usize, max: usize },

    #[error("ошибка декодирования Protobuf: {0}")]
    DecodeError(String),

    #[error("неизвестный или неподдерживаемый криптонабор (CipherSuite): {0}")]
    UnsupportedCipherSuite(i32),

    #[error("некорректные метаданные конверта: {0}")]
    InvalidEnvelopeMetadata(&'static str),
}

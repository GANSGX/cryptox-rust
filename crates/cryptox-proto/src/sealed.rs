//! Передача данных сквозного шифрования. Содержимое пакетов и конвертов сервер не понимает.

use prost::Message;

/// Пакет ключей устройства: по нему другие пользователи приглашают устройство в чат.
#[derive(Clone, PartialEq, Eq, Message)]
pub struct DeviceKeyPackageProto {
    #[prost(bytes = "vec", tag = "1")]
    pub device_id: Vec<u8>,
    #[prost(bytes = "vec", tag = "2")]
    pub key_package: Vec<u8>,
}

/// Конверт для одного устройства получателя.
#[derive(Clone, PartialEq, Eq, Message)]
pub struct SealedDeliveryProto {
    #[prost(string, tag = "1")]
    pub recipient_username: String,
    #[prost(bytes = "vec", tag = "2")]
    pub recipient_device_id: Vec<u8>,
    #[prost(bytes = "vec", tag = "3")]
    pub payload: Vec<u8>,
}

/// Конверт в почтовом ящике устройства. В таком же виде лежит на диске.
#[derive(Clone, PartialEq, Eq, Message)]
pub struct SealedItemProto {
    /// Порядковый номер в ящике, растет без повторов.
    #[prost(uint64, tag = "1")]
    pub sequence: u64,
    #[prost(string, tag = "2")]
    pub sender_username: String,
    #[prost(uint64, tag = "3")]
    pub timestamp_ms: u64,
    #[prost(bytes = "vec", tag = "4")]
    pub payload: Vec<u8>,
}

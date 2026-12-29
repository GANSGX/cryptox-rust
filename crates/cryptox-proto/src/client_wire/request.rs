//! Запрос приложения.

use super::ClientWireOp;
use crate::{
    ChatKeyProto, EncryptedEnvelope, EncryptedVaultBlob, KeyLogKnownProto, PublicKeyBundle,
};
use prost::Message;

#[derive(Clone, PartialEq, Eq, Message)]
pub struct ClientWireRequestProto {
    #[prost(enumeration = "ClientWireOp", tag = "1")]
    pub op: i32,
    #[prost(string, tag = "2")]
    pub caller_username: String,
    #[prost(string, tag = "3")]
    pub peer_username: String,
    #[prost(message, optional, tag = "4")]
    pub auth: Option<AuthRequestProto>,
    #[prost(string, tag = "5")]
    pub search_query: String,
    #[prost(message, optional, tag = "6")]
    pub envelope: Option<EncryptedEnvelope>,
    #[prost(message, optional, tag = "7")]
    pub chat_key: Option<ChatKeyProto>,
    #[prost(string, tag = "8")]
    pub target_message_id: String,
    #[prost(bool, tag = "9")]
    pub delete_for_everyone: bool,
    #[prost(string, tag = "10")]
    pub before_message_id: String,
    #[prost(uint64, tag = "11")]
    pub date_from_ms: u64,
    #[prost(uint64, tag = "12")]
    pub date_to_ms: u64,
    #[prost(uint32, tag = "13")]
    pub limit: u32,
    #[prost(string, tag = "14")]
    pub media_id: String,
    #[prost(uint32, tag = "15")]
    pub chunk_index: u32,
    #[prost(bytes = "vec", tag = "16")]
    pub chunk_data: Vec<u8>,
    /// Личные данные аккаунта, зашифрованные на устройстве.
    #[prost(message, optional, tag = "17")]
    pub private_data: Option<EncryptedVaultBlob>,
    /// Добавить в список чатов ключи: нужно один раз, дальше приложение берет их из памяти.
    #[prost(bool, tag = "18")]
    pub include_keys: bool,
    /// Прислать ключи чата с номерами больше этого.
    #[prost(uint32, tag = "19")]
    pub after_epoch: u32,
    /// Что устройство помнит о журнале ключей.
    #[prost(message, optional, tag = "20")]
    pub known_log: Option<KeyLogKnownProto>,
    /// Размер журнала, который видел собеседник.
    #[prost(uint64, tag = "21")]
    pub peer_log_size: u64,
    /// С какого состояния журнала проверять.
    #[prost(uint64, tag = "22")]
    pub log_epoch: u64,
    /// Какой вход завершить или подтвердить: номер из списка устройств.
    #[prost(bytes = "vec", tag = "23")]
    pub device_id: Vec<u8>,
    /// Новое имя, которое увидят другие люди.
    #[prost(string, tag = "24")]
    pub display_name: String,
}

/// Поля входа, регистрации и сброса пароля. Сообщения `OPAQUE` не раскрывают пароль.
#[derive(Clone, PartialEq, Eq, Message)]
pub struct AuthRequestProto {
    #[prost(enumeration = "super::CredentialKind", tag = "1")]
    pub credential: i32,
    /// Номер начатого входа или разрешение на сброс пароля.
    #[prost(bytes = "vec", tag = "2")]
    pub login_id: Vec<u8>,
    /// Сообщение `OPAQUE` для пароля (или для выбранного способа входа).
    #[prost(bytes = "vec", tag = "3")]
    pub opaque_message: Vec<u8>,
    /// Сообщение `OPAQUE` для ключа восстановления при регистрации.
    #[prost(bytes = "vec", tag = "4")]
    pub opaque_recovery_message: Vec<u8>,
    #[prost(string, tag = "5")]
    pub email: String,
    #[prost(string, tag = "6")]
    pub display_name: String,
    #[prost(message, optional, tag = "7")]
    pub public_keys: Option<PublicKeyBundle>,
    #[prost(message, optional, tag = "8")]
    pub password_vault: Option<EncryptedVaultBlob>,
    #[prost(message, optional, tag = "9")]
    pub recovery_vault: Option<EncryptedVaultBlob>,
    /// Прежний главный секрет, запертый новым. Нужен при смене ключей аккаунта.
    #[prost(message, optional, tag = "10")]
    pub previous_master: Option<EncryptedVaultBlob>,
    /// Сообщение `OPAQUE` для нового пароля. В `opaque_message` при этом подтверждается старый.
    #[prost(bytes = "vec", tag = "11")]
    pub opaque_new_password: Vec<u8>,
}

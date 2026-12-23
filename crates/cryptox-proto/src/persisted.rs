//! Записи, которые хранятся только на диске сервера.

use crate::{EncryptedVaultBlob, PublicKeyBundle};
use prost::Message;

/// Запись зарегистрированного аккаунта для постоянного зашифрованного хранения в `cryptox-storage` (`redb`).
#[derive(Clone, PartialEq, Eq, Message)]
pub struct PersistedUserAccountProto {
    #[prost(bytes = "vec", tag = "1")]
    pub tenant_id: Vec<u8>,
    #[prost(bytes = "vec", tag = "2")]
    pub user_id: Vec<u8>,
    #[prost(string, tag = "3")]
    pub username: String,
    #[prost(string, tag = "4")]
    pub display_name: String,
    #[prost(string, tag = "5")]
    pub email: String,
    #[prost(bytes = "vec", tag = "6")]
    pub auth_verifying_key: Vec<u8>,
    #[prost(message, optional, tag = "7")]
    pub public_key_bundle: Option<PublicKeyBundle>,
    #[prost(message, optional, tag = "8")]
    pub password_vault_blob: Option<EncryptedVaultBlob>,
    #[prost(string, tag = "9")]
    pub recovery_key: String,
    #[prost(message, optional, tag = "10")]
    pub recovery_vault_blob: Option<EncryptedVaultBlob>,
    #[prost(string, repeated, tag = "11")]
    pub deleted_for_me_message_ids: Vec<String>,
    /// Имена собеседников, с которыми есть переписка.
    #[prost(string, repeated, tag = "12")]
    pub chat_partners: Vec<String>,
}

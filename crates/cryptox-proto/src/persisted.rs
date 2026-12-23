//! Записи, которые хранятся только на диске сервера.

use crate::{EncryptedVaultBlob, PublicKeyBundle};
use prost::Message;

/// Аккаунт. Прочитать переписку по этой записи нельзя: закрытые ключи лежат в сейфах,
/// запертых паролем и ключом восстановления, а их сервер не знает.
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
    #[prost(message, optional, tag = "6")]
    pub public_key_bundle: Option<PublicKeyBundle>,
    /// Запись `OPAQUE` для входа по паролю.
    #[prost(bytes = "vec", tag = "7")]
    pub password_record: Vec<u8>,
    #[prost(message, optional, tag = "8")]
    pub password_vault: Option<EncryptedVaultBlob>,
    /// Запись `OPAQUE` для входа по ключу восстановления.
    #[prost(bytes = "vec", tag = "9")]
    pub recovery_record: Vec<u8>,
    #[prost(message, optional, tag = "10")]
    pub recovery_vault: Option<EncryptedVaultBlob>,
    #[prost(string, repeated, tag = "11")]
    pub deleted_for_me_message_ids: Vec<String>,
    /// Имена собеседников, с которыми есть переписка.
    #[prost(string, repeated, tag = "12")]
    pub chat_partners: Vec<String>,
    /// Прежние открытые ключи, от старых к новым.
    #[prost(message, repeated, tag = "13")]
    pub previous_keys: Vec<PublicKeyBundle>,
    /// Прежние главные секреты: каждый заперт следующим.
    #[prost(message, repeated, tag = "14")]
    pub previous_masters: Vec<EncryptedVaultBlob>,
}

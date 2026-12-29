//! Ответ сервера и событие реального времени.

use crate::{
    ChatKeyProto, EncryptedEnvelope, EncryptedVaultBlob, KeyLogAuditProto, KeyLogProofProto,
    PublicKeyChainProto,
};
use prost::Message;

#[derive(Clone, PartialEq, Eq, Message)]
pub struct ClientWireResponseProto {
    #[prost(bool, tag = "1")]
    pub ok: bool,
    #[prost(string, tag = "2")]
    pub error_message: String,
    /// По нему приложение ставит время сообщений, даже если часы устройства врут.
    #[prost(uint64, tag = "3")]
    pub server_time_ms: u64,
    #[prost(string, tag = "4")]
    pub username: String,
    #[prost(string, tag = "5")]
    pub display_name: String,
    #[prost(message, optional, tag = "6")]
    pub auth: Option<AuthResponseProto>,
    #[prost(message, repeated, tag = "7")]
    pub peers: Vec<ClientDirectoryPeerProto>,
    #[prost(message, repeated, tag = "8")]
    pub messages: Vec<StoredMessageProto>,
    #[prost(bool, tag = "9")]
    pub has_more: bool,
    #[prost(string, tag = "10")]
    pub next_before_message_id: String,
    #[prost(message, repeated, tag = "11")]
    pub chat_keys: Vec<ChatKeyProto>,
    #[prost(bytes = "vec", repeated, tag = "12")]
    pub media_chunks: Vec<Vec<u8>>,
    #[prost(message, optional, tag = "13")]
    pub private_data: Option<EncryptedVaultBlob>,
    /// Ключи собеседника. В ответах про сам аккаунт: ключи его владельца.
    #[prost(message, optional, tag = "14")]
    pub public_keys: Option<PublicKeyChainProto>,
    #[prost(message, optional, tag = "15")]
    pub key_log: Option<KeyLogProofProto>,
    #[prost(message, optional, tag = "16")]
    pub key_log_audit: Option<KeyLogAuditProto>,
    /// Запрос отклонен, потому что у кого-то из участников чата сменились ключи.
    #[prost(bool, tag = "17")]
    pub keys_outdated: bool,
    /// Устройства, с которых открыт аккаунт. Первым идет то, которое спрашивает.
    #[prost(message, repeated, tag = "18")]
    pub devices: Vec<DeviceProto>,
    /// До какого времени этому устройству нельзя менять пароль и завершать более ранние входы.
    /// Ноль: можно уже сейчас.
    #[prost(uint64, tag = "19")]
    pub limited_until_ms: u64,
    /// Чья база городов. Пусто, если места на этом сервере не определяются.
    #[prost(string, tag = "20")]
    pub place_source: String,
    /// Уведомления о входах, от старых к новым.
    #[prost(message, repeated, tag = "21")]
    pub login_notices: Vec<LoginNoticeProto>,
}

/// Чем закончился вход, о котором уведомили.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, prost::Enumeration)]
#[repr(i32)]
pub enum LoginState {
    /// Устройство в аккаунте, хозяин еще не ответил.
    Open = 0,
    /// Хозяин ответил «Это я».
    Confirmed = 1,
    /// Вход завершил хозяин.
    Ended = 2,
    /// Устройство вышло само, или срок входа истек.
    Left = 3,
}

/// Уведомление о входе. Возможности посчитаны для спрашивающего устройства.
#[derive(Clone, PartialEq, Eq, Message)]
pub struct LoginNoticeProto {
    /// Тот же номер, что в списке устройств.
    #[prost(bytes = "vec", tag = "1")]
    pub id: Vec<u8>,
    #[prost(string, tag = "2")]
    pub name: String,
    #[prost(uint64, tag = "3")]
    pub created_ms: u64,
    /// Место на момент входа. Код страны, например `RU`.
    #[prost(string, tag = "4")]
    pub country: String,
    #[prost(string, tag = "5")]
    pub city: String,
    #[prost(bool, tag = "6")]
    pub is_local: bool,
    #[prost(bool, tag = "7")]
    pub is_vpn: bool,
    #[prost(enumeration = "LoginState", tag = "8")]
    pub state: i32,
    /// Это вход спрашивающего устройства.
    #[prost(bool, tag = "9")]
    pub is_own: bool,
    #[prost(bool, tag = "10")]
    pub can_end: bool,
    #[prost(bool, tag = "11")]
    pub can_confirm: bool,
}

/// Вход в аккаунт с одного устройства.
#[derive(Clone, PartialEq, Eq, Message)]
pub struct DeviceProto {
    #[prost(bytes = "vec", tag = "1")]
    pub id: Vec<u8>,
    /// Например «Chrome 143, Windows 11». Пусто, если узнать не удалось.
    #[prost(string, tag = "2")]
    pub name: String,
    #[prost(uint64, tag = "3")]
    pub last_used_ms: u64,
    /// Устройство, которое спрашивает.
    #[prost(bool, tag = "4")]
    pub is_current: bool,
    /// Может ли спрашивающее устройство его завершить.
    #[prost(bool, tag = "5")]
    pub can_end: bool,
    /// Когда с устройства вошли.
    #[prost(uint64, tag = "6")]
    pub created_ms: u64,
    #[prost(string, tag = "7")]
    pub model: String,
    #[prost(string, tag = "8")]
    pub address: String,
    /// Код страны, например `RU`.
    #[prost(string, tag = "9")]
    pub country: String,
    #[prost(string, tag = "10")]
    pub city: String,
    #[prost(bool, tag = "11")]
    pub is_local: bool,
    #[prost(bool, tag = "12")]
    pub is_vpn: bool,
}

#[derive(Clone, PartialEq, Eq, Message)]
pub struct AuthResponseProto {
    #[prost(bytes = "vec", tag = "1")]
    pub login_id: Vec<u8>,
    #[prost(bytes = "vec", tag = "2")]
    pub opaque_message: Vec<u8>,
    #[prost(bytes = "vec", tag = "3")]
    pub opaque_recovery_message: Vec<u8>,
    /// Организация, в которой создается аккаунт.
    #[prost(bytes = "vec", tag = "4")]
    pub tenant_id: Vec<u8>,
    /// Сейф, который открывается подтвержденным способом входа.
    #[prost(message, optional, tag = "5")]
    pub vault: Option<EncryptedVaultBlob>,
    /// Прежние главные секреты, от старых к новым. Каждый заперт следующим.
    #[prost(message, optional, tag = "6")]
    pub previous_masters: Option<PreviousMastersProto>,
    /// Ответ на `opaque_new_password`.
    #[prost(bytes = "vec", tag = "7")]
    pub opaque_new_password: Vec<u8>,
}

#[derive(Clone, PartialEq, Eq, Message)]
pub struct PreviousMastersProto {
    #[prost(message, repeated, tag = "1")]
    pub vaults: Vec<EncryptedVaultBlob>,
}

/// Сообщение из истории.
#[derive(Clone, PartialEq, Eq, Message)]
pub struct StoredMessageProto {
    #[prost(message, optional, tag = "1")]
    pub envelope: Option<EncryptedEnvelope>,
    #[prost(bool, tag = "2")]
    pub is_read_by_peer: bool,
}

#[derive(Clone, PartialEq, Eq, Message)]
pub struct ClientDirectoryPeerProto {
    #[prost(string, tag = "1")]
    pub username: String,
    #[prost(string, tag = "2")]
    pub display_name: String,
    #[prost(bool, tag = "3")]
    pub is_online: bool,
    #[prost(uint64, tag = "4")]
    pub last_seen_ms: u64,
    #[prost(uint32, tag = "5")]
    pub unread_count: u32,
    /// Последнее сообщение чата. Заполняется в списке чатов.
    #[prost(message, optional, tag = "6")]
    pub last_message: Option<StoredMessageProto>,
    /// Ключ, которым зашифровано `last_message`. Как и `public_keys`, приходит по `include_keys`.
    #[prost(message, optional, tag = "7")]
    pub last_message_key: Option<ChatKeyProto>,
    #[prost(message, optional, tag = "8")]
    pub public_keys: Option<PublicKeyChainProto>,
}

#[derive(Clone, PartialEq, Eq, Message)]
pub struct ClientWireWsEventProto {
    #[prost(string, tag = "1")]
    pub event_type: String,
    #[prost(string, tag = "2")]
    pub sender: String,
    #[prost(string, tag = "3")]
    pub recipient: String,
    #[prost(uint32, tag = "4")]
    pub wire_bytes_len: u32,
    #[prost(uint64, tag = "5")]
    pub timestamp_ms: u64,
}

//! Ответы сервисов каталога, сообщений и статусов.

use crate::{EncryptedEnvelope, PublicKeyBundle};
use prost::Message;
use serde::{Deserialize, Serialize};

/// Карточка сотрудника в корпоративном справочнике (`user-directory-svc`), возвращаемая
/// при поиске по `@username`. Содержит проверенный `PublicKeyBundle` для мгновенного старта E2EE-чата
/// и 32-байтный хеш журнала прозрачности ключей (`transparency_log_hash`, IETF Key Transparency).
#[derive(Clone, PartialEq, Eq, Message, Serialize, Deserialize)]
pub struct DirectoryEntryProto {
    #[prost(bytes = "vec", tag = "1")]
    pub tenant_id: Vec<u8>,
    #[prost(bytes = "vec", tag = "2")]
    pub user_id: Vec<u8>,
    #[prost(string, tag = "3")]
    pub username: String,
    #[prost(string, tag = "4")]
    pub display_name: String,
    #[prost(message, optional, tag = "5")]
    pub public_key_bundle: Option<PublicKeyBundle>,
    /// Криптографический хеш записи в цепочке Key Transparency организации (32 байта BLAKE3).
    #[prost(bytes = "vec", tag = "6")]
    pub transparency_log_hash: Vec<u8>,
    /// Порядковый номер записи в аудит-реестре ключей организации.
    #[prost(uint64, tag = "7")]
    pub transparency_seq: u64,
}

/// Бинарный ответ поиска сотрудников по префиксу `@username` (`SearchUsersResponse`).
#[derive(Clone, PartialEq, Eq, Message, Serialize, Deserialize)]
pub struct SearchUsersResponse {
    #[prost(message, repeated, tag = "1")]
    pub entries: Vec<DirectoryEntryProto>,
    /// Текущая вершина (Root Hash) дерева/цепочки Key Transparency организации.
    #[prost(bytes = "vec", tag = "2")]
    pub tenant_transparency_head: Vec<u8>,
}

/// Подтверждение доставки/сохранения слепого конверта от `messaging-svc` (`SendMessageAckProto`).
#[derive(Clone, PartialEq, Eq, Message, Serialize, Deserialize)]
pub struct SendMessageAckProto {
    #[prost(bytes = "vec", tag = "1")]
    pub channel_id: Vec<u8>,
    #[prost(bytes = "vec", tag = "2")]
    pub message_id: Vec<u8>,
    #[prost(uint64, tag = "3")]
    pub server_received_at_ms: u64,
    /// `true`, если пакет с таким `message_id` уже был сохранен ранее (идемпотентная дедупликация).
    #[prost(bool, tag = "4")]
    pub was_deduplicated: bool,
}

/// Страница курсорной облачной истории чата (`ChannelHistoryPageProto`).
///
/// Пагинация выполняется строго по `UUIDv7` курсору `next_before_message_id` за O(log N) без `OFFSET` и `COUNT(*)`.
#[derive(Clone, PartialEq, Eq, Message, Serialize, Deserialize)]
pub struct ChannelHistoryPageProto {
    #[prost(bytes = "vec", tag = "1")]
    pub channel_id: Vec<u8>,
    /// Зашифрованные конверты сообщений (в хронологическом порядке или обратном от курсора).
    #[prost(message, repeated, tag = "2")]
    pub envelopes: Vec<EncryptedEnvelope>,
    /// Курсор `MessageId` (UUIDv7) для запроса следующей более старой страницы истории (пустой, если достигнуто начало чата).
    #[prost(bytes = "vec", tag = "3")]
    pub next_before_cursor: Vec<u8>,
    #[prost(bool, tag = "4")]
    pub has_more: bool,
}

/// Событие обновления водораздела прочтения чата (`ReadReceiptWatermarkProto`, архитектура Discord Read States).
///
/// Вместо хранения статуса каждого сообщения по отдельности хранит только один монотонно растущий
/// указатель `last_read_message_id` (`UUIDv7`) для пары `(channel_id, user_id)`.
#[derive(Clone, PartialEq, Eq, Message, Serialize, Deserialize)]
pub struct ReadReceiptWatermarkProto {
    #[prost(bytes = "vec", tag = "1")]
    pub tenant_id: Vec<u8>,
    #[prost(bytes = "vec", tag = "2")]
    pub channel_id: Vec<u8>,
    #[prost(bytes = "vec", tag = "3")]
    pub user_id: Vec<u8>,
    #[prost(bytes = "vec", tag = "4")]
    pub last_read_message_id: Vec<u8>,
    #[prost(uint64, tag = "5")]
    pub updated_at_ms: u64,
}

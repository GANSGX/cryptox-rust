//! Таблицы `redb`. Имена менять нельзя: по ним открываются существующие базы.

use redb::TableDefinition;

/// Журнал сообщений: `[16B TenantId || 16B ChannelId || 16B MessageId] -> SealedRecord`.
pub(crate) const MESSAGES_TIMELINE_TABLE: TableDefinition<[u8; 48], &[u8]> =
    TableDefinition::new("messages_timeline_v2");

/// Ключи чатов: `[16B TenantId || 16B ChannelId || 4B номер (big-endian)] -> SealedRecord`.
pub(crate) const CHAT_KEYS_TABLE: TableDefinition<[u8; 36], &[u8]> =
    TableDefinition::new("chat_keys_v1");

/// Личные данные аккаунтов, зашифрованные на устройстве: `[16B TenantId || 16B UserId]`.
pub(crate) const PRIVATE_DATA_TABLE: TableDefinition<[u8; 32], &[u8]> =
    TableDefinition::new("private_data_v1");

/// Отметки прочтения: `[16B TenantId || 16B ChannelId || 16B UserId] -> SealedRecord`.
pub(crate) const READ_WATERMARKS_TABLE: TableDefinition<[u8; 48], &[u8]> =
    TableDefinition::new("read_watermarks_v1");

/// Аккаунты под слепым индексом: `[16B TenantId || 32B BlindHash(username)] -> SealedRecord`.
pub(crate) const ACCOUNTS_TABLE: TableDefinition<[u8; 48], &[u8]> =
    TableDefinition::new("accounts_v2");

/// Фрагменты голосовых и файлов:
/// `[16B TenantId || 16B MediaId || 4B номер (big-endian)] -> SealedRecord`.
pub(crate) const MEDIA_CHUNKS_TABLE: TableDefinition<[u8; 36], &[u8]> =
    TableDefinition::new("media_chunks_v1");

/// Карточки файлов: владелец, размер и приложен ли файл. `[16B TenantId || 16B MediaId]`.
pub(crate) const MEDIA_TABLE: TableDefinition<[u8; 32], &[u8]> = TableDefinition::new("media_v1");

/// Удалено только у себя: `[16B TenantId || 16B ChannelId || 16B MessageId || 16B UserId]`.
pub(crate) const HIDDEN_MESSAGES_TABLE: TableDefinition<[u8; 64], &[u8]> =
    TableDefinition::new("hidden_messages_v1");

/// Списки чатов: `[16B TenantId || 16B UserId || 16B UserId собеседника]`.
pub(crate) const CHATS_TABLE: TableDefinition<[u8; 48], &[u8]> = TableDefinition::new("chats_v1");

/// Место, занятое сообщениями человека: `[16B TenantId || 16B UserId] -> SealedRecord`.
pub(crate) const MESSAGE_BYTES_TABLE: TableDefinition<[u8; 32], &[u8]> =
    TableDefinition::new("message_bytes_v1");

/// Сессии входа. Ключ: `BLAKE3` от токена, сам токен на диск не попадает.
pub(crate) const SESSIONS_TABLE: TableDefinition<[u8; 32], &[u8]> =
    TableDefinition::new("sessions_v2");

/// Уведомления о входах: `[16B TenantId || 16B UserId] -> SealedRecord`.
pub(crate) const LOGIN_NOTICES_TABLE: TableDefinition<[u8; 32], &[u8]> =
    TableDefinition::new("login_notices_v1");

/// Секреты сервера: `[16B TenantId || 16B назначение] -> SealedRecord`.
pub(crate) const SERVER_SECRETS_TABLE: TableDefinition<[u8; 32], &[u8]> =
    TableDefinition::new("server_secrets_v1");

/// Открытый журнал ключей: `[16B TenantId || ключ записи] -> SealedRecord`.
pub(crate) const KEY_LOG_TABLE: TableDefinition<&[u8], &[u8]> = TableDefinition::new("key_log_v1");

/// Ключ данных, запертый корневым ключом: `[16B номер корневого ключа] -> обертка`.
pub(crate) const KEY_RING_TABLE: TableDefinition<[u8; 16], &[u8]> =
    TableDefinition::new("key_ring_v1");

/// Подпись содержимого. Есть только в резервной копии.
pub(crate) const BACKUP_TABLE: TableDefinition<&[u8], &[u8]> = TableDefinition::new("backup_v1");

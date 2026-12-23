//! Таблицы `redb`. Имена менять нельзя: по ним открываются существующие базы.

use redb::TableDefinition;

/// Таблица 1: 48-байтный составной индекс истории чатов `[16B TenantId || 16B ChannelId || 16B MessageId] -> SealedRecord`.
pub(crate) const MESSAGES_TIMELINE_TABLE: TableDefinition<[u8; 48], &[u8]> =
    TableDefinition::new("messages_timeline_v1");

/// Таблица 2: 48-байтный слепой индекс `@username` `[16B TenantId || 32B BlindHash(username)] -> SealedRecord`.
pub(crate) const BLIND_USERNAME_TABLE: TableDefinition<[u8; 48], &[u8]> =
    TableDefinition::new("blind_username_idx_v1");

/// Таблица 3: 32-байтный индекс зашифрованных облачных сейфов `[16B TenantId || 16B UserId] -> SealedRecord`.
pub(crate) const VAULT_BLOBS_TABLE: TableDefinition<[u8; 32], &[u8]> =
    TableDefinition::new("vault_blobs_v1");

/// Таблица 4: 48-байтный индекс схлопнутых статусов прочтения `[16B TenantId || 16B ChannelId || 16B UserId] -> SealedRecord`.
pub(crate) const READ_WATERMARKS_TABLE: TableDefinition<[u8; 48], &[u8]> =
    TableDefinition::new("read_watermarks_v1");

/// Таблица 5: 48-байтный слепой индекс постоянных аккаунтов `[16B TenantId || 32B BlindHash(username)] -> SealedRecord`.
pub(crate) const ACCOUNTS_TABLE: TableDefinition<[u8; 48], &[u8]> =
    TableDefinition::new("accounts_v1");

/// Таблица 6: 36-байтный составной индекс аудио-чанков голосовых сообщений
/// `[16B TenantId || 16B MediaId (UUIDv7) || 4B ChunkIndex (u32 big-endian)] -> SealedRecord`.
pub(crate) const VOICE_CHUNKS_TABLE: TableDefinition<[u8; 36], &[u8]> =
    TableDefinition::new("voice_chunks_v1");

/// Сессии входа. Ключ: `BLAKE3` от токена, сам токен на диск не попадает.
pub(crate) const SESSIONS_TABLE: TableDefinition<[u8; 32], &[u8]> =
    TableDefinition::new("sessions_v1");

/// Пакеты ключей: `[16B TenantId || 32B BlindHash(username) || 16B DeviceId || 8B номер] -> SealedRecord`.
/// Номер 0 занят запасным многоразовым пакетом.
pub(crate) const KEY_PACKAGES_TABLE: TableDefinition<[u8; 72], &[u8]> =
    TableDefinition::new("key_packages_v1");

/// Почтовые ящики устройств, ключ устроен так же. Номер 0 хранит последний выданный номер.
pub(crate) const SEALED_MAILBOX_TABLE: TableDefinition<[u8; 72], &[u8]> =
    TableDefinition::new("sealed_mailbox_v1");

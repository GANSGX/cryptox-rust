//! `cryptox-storage`: зашифрованное хранилище сервера на `redb` (B+дерево, ACID).
//!
//! 1. Каждая запись шифруется ключом организации (`XChaCha20-Poly1305`) и привязана к своему ключу
//!    в таблице: изменить или переставить строки в файле незаметно нельзя.
//! 2. Имена пользователей в файле не видны: аккаунты лежат под слепым индексом (`BLAKE3` с ключом).
//! 3. Сообщения чата лежат рядом и по порядку времени: `TenantId || ChannelId || UUIDv7`.
//! 4. Параллельные сообщения попадают на диск одной транзакцией.
//!
//! Это второй слой защиты. Сами сообщения, файлы и ключи чатов приходят сюда уже
//! зашифрованными на устройствах, и сервер их не читает.

mod account_table;
mod aead;
mod backup;
mod chat_key_table;
mod chat_table;
mod group_commit;
mod hidden_table;
mod key_log_table;
mod key_ring;
mod login_notice_table;
mod media_table;
mod message_table;
mod private_data_table;
mod record_crypto;
mod secret_table;
mod session_table;
mod tables;
mod usage_table;
mod watermark_table;

pub use backup::{BackupInfo, restore_backup, verify_backup};
pub use chat_table::SavedChat;
pub use key_ring::{add_root_key, retire_other_root_keys};
pub use login_notice_table::{LoginAnswer, LoginNotice};
pub use media_table::{ChunkOutcome, MediaId, NewChunk, StoredMedia};
pub use message_table::HistoryRange;
pub use secret_table::{SecretName, ServiceKey};
pub use session_table::PersistedSession;

use cryptox_proto::{ProtoError, ReadReceiptWatermarkProto};
use dashmap::DashMap;
use redb::Database;
use std::{
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
};
use tables::{
    ACCOUNTS_TABLE, CHAT_KEYS_TABLE, CHATS_TABLE, HIDDEN_MESSAGES_TABLE, KEY_LOG_TABLE,
    LOGIN_NOTICES_TABLE, MEDIA_CHUNKS_TABLE, MEDIA_TABLE, MESSAGE_BYTES_TABLE,
    MESSAGES_TIMELINE_TABLE, PRIVATE_DATA_TABLE, READ_WATERMARKS_TABLE, SERVER_SECRETS_TABLE,
    SESSIONS_TABLE,
};
use thiserror::Error;

pub(crate) fn redb_err(e: impl std::fmt::Display) -> StorageError {
    StorageError::Redb(e.to_string())
}

/// Фиксирует транзакцию. На медленном диске ждут именно здесь, поэтому шаг виден в пути запроса.
pub(crate) fn commit(txn: redb::WriteTransaction) -> Result<(), StorageError> {
    let _step = tracing::info_span!("disk_write").entered();
    txn.commit().map_err(redb_err)
}

#[derive(Debug, Error)]
pub enum StorageError {
    #[error("ошибка бинарного протокола: {0}")]
    Proto(#[from] ProtoError),

    #[error("ошибка дискового движка redb: {0}")]
    Redb(String),

    #[error("ключ не подходит к этой базе")]
    WrongRootKey,

    #[error("служебный ключ не подходит к этой базе")]
    WrongServiceKey,

    #[error("база создана старой версией сервера, начните с новой")]
    UnsupportedFormat,

    #[error("это не резервная копия")]
    NotABackup,

    #[error("работа прервана")]
    Cancelled,

    #[error("файл: {0}")]
    File(String),

    #[error("не удалось зашифровать запись")]
    Encryption,

    #[error("данные на диске повреждены или подменены")]
    DiskTamperDetected,

    #[error("некорректный поисковый ключ: {0}")]
    InvalidKey(&'static str),
}

/// Статистика работы двухуровневого кэша (L1 RAM vs L2 Encrypted Disk).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StorageMetricsSnapshot {
    pub l1_cache_hits: u64,
    pub l2_disk_reads: u64,
    pub disk_group_commits: u64,
    pub disk_records_written: u64,
}

/// Зашифрованный дисковый движок хранения `EncryptedStorageEngine`.
pub struct EncryptedStorageEngine {
    db: Database,
    message_commits: group_commit::MessageCommitQueue,
    /// Ключ данных. При остановке сервера затирается в памяти.
    data_key: aead::Key,
    max_l1_entries: usize,
    /// L1 Hot Cache для водоразделов прочтения по `[u8; 48]`.
    l1_watermark_cache: DashMap<[u8; 48], ReadReceiptWatermarkProto>,
    /// Недавние фрагменты файлов.
    l1_media_cache: DashMap<[u8; 36], Arc<Vec<u8>>>,
    /// Метрики попаданий в L1 и чтений с L2 диска.
    l1_hits: AtomicU64,
    l2_reads: AtomicU64,
    group_commits: AtomicU64,
    records_written: AtomicU64,
    /// Сколько байт записей зашифровано для диска и сколько места освободилось с запуска.
    sealed_bytes: AtomicU64,
    removed_bytes: AtomicU64,
}

/// Сколько записано на диск и сколько удалено с запуска.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DiskTraffic {
    pub written: u64,
    /// Файлы и длинные сообщения: место от коротких записей возвращается не сразу.
    pub removed: u64,
}

/// Сжимает файл базы, чтобы вернуть системе место от удаленного. База должна быть закрыта.
pub fn compact_database(path: &Path) -> Result<bool, StorageError> {
    let mut db = Database::open(path).map_err(redb_err)?;
    db.compact().map_err(redb_err)
}

impl EncryptedStorageEngine {
    /// Открывает или создает зашифрованный файл базы данных `redb` на диске
    /// и его таблицы.
    pub fn open_or_create(
        path: impl AsRef<Path>,
        root_key: &[u8; 32],
        max_l1_entries: usize,
    ) -> Result<Self, StorageError> {
        let db = Database::create(path).map_err(redb_err)?;

        // Таблицы создаются сразу: иначе чтение из новой базы вернуло бы ошибку
        let txn = db.begin_write().map_err(redb_err)?;
        for table in [
            MESSAGES_TIMELINE_TABLE,
            ACCOUNTS_TABLE,
            READ_WATERMARKS_TABLE,
            CHATS_TABLE,
        ] {
            txn.open_table(table).map_err(redb_err)?;
        }
        for table in [CHAT_KEYS_TABLE, MEDIA_CHUNKS_TABLE] {
            txn.open_table(table).map_err(redb_err)?;
        }
        for table in [
            PRIVATE_DATA_TABLE,
            SESSIONS_TABLE,
            LOGIN_NOTICES_TABLE,
            SERVER_SECRETS_TABLE,
            MEDIA_TABLE,
            MESSAGE_BYTES_TABLE,
        ] {
            txn.open_table(table).map_err(redb_err)?;
        }
        txn.open_table(HIDDEN_MESSAGES_TABLE).map_err(redb_err)?;
        txn.open_table(KEY_LOG_TABLE).map_err(redb_err)?;
        txn.commit().map_err(redb_err)?;
        let data_key = key_ring::load_or_create(&db, root_key)?;

        let cap = max_l1_entries.clamp(64, 1_000_000);
        Ok(Self {
            db,
            message_commits: group_commit::MessageCommitQueue::default(),
            data_key,
            max_l1_entries: cap,
            l1_watermark_cache: DashMap::with_capacity(cap.min(16_384)),
            l1_media_cache: DashMap::with_capacity(cap.min(2_048)),
            l1_hits: AtomicU64::new(0),
            l2_reads: AtomicU64::new(0),
            group_commits: AtomicU64::new(0),
            records_written: AtomicU64::new(0),
            sealed_bytes: AtomicU64::new(0),
            removed_bytes: AtomicU64::new(0),
        })
    }

    #[must_use]
    pub fn metrics(&self) -> StorageMetricsSnapshot {
        StorageMetricsSnapshot {
            l1_cache_hits: self.l1_hits.load(Ordering::Relaxed),
            l2_disk_reads: self.l2_reads.load(Ordering::Relaxed),
            disk_group_commits: self.group_commits.load(Ordering::Relaxed),
            disk_records_written: self.records_written.load(Ordering::Relaxed),
        }
    }

    #[must_use]
    pub fn disk_traffic(&self) -> DiskTraffic {
        DiskTraffic {
            written: self.sealed_bytes.load(Ordering::Relaxed),
            removed: self.removed_bytes.load(Ordering::Relaxed),
        }
    }

    pub(crate) fn note_freed(&self, bytes: u64) {
        self.removed_bytes.fetch_add(bytes, Ordering::Relaxed);
    }

    /// Принудительно очищает весь горячий L1 RAM-кэш (для тестирования вытеснения памяти
    /// и проверки того, что L2 диск прозрачно восстанавливает любые данные).
    pub fn evict_all_l1_caches(&self) {
        self.l1_watermark_cache.clear();
        self.l1_media_cache.clear();
    }
}

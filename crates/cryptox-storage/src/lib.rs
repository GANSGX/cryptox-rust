//! `cryptox-storage` — Зашифрованный дисковый ACID-движок хранения на базе `redb` (Copy-on-Write B+Tree),
//! составных 48-байтных индексов, слепых крипто-индексов (`Blind Index`) и двухуровневого кэша (L1 RAM + L2 Disk).
//!
//! Архитектурные гарантии (OWASP ASVS v5.0 L3 / NSA CNSA 2.0 / 152-ФЗ):
//! 1. **Storage-at-Rest Envelope Encryption:** каждая запись перед попаданием на физический диск
//!    шифруется уникальным для организации ключом `StorageTenantKey` (`AES-256-GCM`) с привязкой
//!    первичного ключа таблицы в `AAD` (защита от подмены строк в файле БД админом или хакером).
//! 2. **Слепые Индексы (`Cryptographic Blind Indexing`):** точный поиск по `@username` на диске
//!    выполняется по 48-байтному ключу `[16B TenantId || 32B BLAKE3_Keyed(BlindKey, username)]`.
//!    В файле БД на диске нет открытых строк `@username` или имен сотрудников (`0%` утечки при краже SSD).
//! 3. **Составной 48-байтный индекс сообщений (`[16B TenantId || 16B ChannelId || 16B MessageId (UUIDv7)]`):**
//!    все сообщения одного чата физически лежат рядом в B+Tree на диске в хронологическом порядке.
//!    Курсорная выборка `before_cursor` выполняется одним `table.range()` за O(log N) без `OFFSET` и `COUNT(*)`.
//! 4. **L1 Hot Cache + Group Commit Batcher:** горячие данные отдаются из L1 RAM за микросекунды
//!    с контролем потолка памяти (`max_l1_capacity`), а пакетная запись (`Group Commit`) сбрасывает
//!    тысячи зашифрованных записей за одну ACID-транзакцию диска.

mod account_table;
mod directory_table;
mod group_commit;
mod key_package_table;
mod media_table;
mod message_table;
mod record_crypto;
mod sealed_mailbox;
mod session_table;
mod tables;
mod vault_table;
mod watermark_table;

pub use key_package_table::DeviceId16;
pub use session_table::PersistedSession;

use cryptox_proto::{
    DirectoryEntryProto, EncryptedVaultBlob, ProtoError, ReadReceiptWatermarkProto,
};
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
    ACCOUNTS_TABLE, BLIND_USERNAME_TABLE, KEY_PACKAGES_TABLE, MESSAGES_TIMELINE_TABLE,
    READ_WATERMARKS_TABLE, SEALED_MAILBOX_TABLE, SESSIONS_TABLE, VAULT_BLOBS_TABLE,
    VOICE_CHUNKS_TABLE,
};
use thiserror::Error;
use zeroize::Zeroizing;

pub(crate) fn redb_err(e: impl std::fmt::Display) -> StorageError {
    StorageError::Redb(e.to_string())
}

#[derive(Debug, Error)]
pub enum StorageError {
    #[error("ошибка бинарного протокола: {0}")]
    Proto(#[from] ProtoError),

    #[error("ошибка дискового движка redb: {0}")]
    Redb(String),

    #[error("ОБНАРУЖЕНА ПОДМЕНА ИЛИ ПОВРЕЖДЕНИЕ ДАННЫХ НА ДИСКЕ (Disk Tamper / AEAD AAD Failure)")]
    DiskTamperDetected,

    #[error("превышен предел: {0}")]
    LimitReached(&'static str),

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
    /// 256-битный корневой мастер-ключ хранилища (в проде загружается из KMS / HSM / TPM сервера).
    /// Обернут в `Zeroizing`, поэтому автоматически затирается нулями в RAM при остановке сервера.
    storage_root_key: Zeroizing<[u8; 32]>,
    max_l1_entries: usize,
    /// L1 Hot Cache для карточек сотрудников по слепому ключу `[u8; 48]`.
    l1_directory_cache: DashMap<[u8; 48], Arc<DirectoryEntryProto>>,
    /// L1 Hot Cache для облачных сейфов по `[u8; 32]`.
    l1_vault_cache: DashMap<[u8; 32], Arc<EncryptedVaultBlob>>,
    /// L1 Hot Cache для водоразделов прочтения по `[u8; 48]`.
    l1_watermark_cache: DashMap<[u8; 48], ReadReceiptWatermarkProto>,
    /// L1 Hot Cache для горячих аудио-чанков голосовых по `[u8; 36]`.
    l1_voice_chunk_cache: DashMap<[u8; 36], Arc<Vec<u8>>>,
    /// Метрики попаданий в L1 и чтений с L2 диска.
    l1_hits: AtomicU64,
    l2_reads: AtomicU64,
    group_commits: AtomicU64,
    records_written: AtomicU64,
}

impl EncryptedStorageEngine {
    /// Открывает или создает зашифрованный файл базы данных `redb` на диске
    /// и инициализирует все 4 B+Tree таблицы.
    pub fn open_or_create(
        path: impl AsRef<Path>,
        storage_root_key: [u8; 32],
        max_l1_entries: usize,
    ) -> Result<Self, StorageError> {
        let db = Database::create(path).map_err(redb_err)?;

        // Гарантируем создание таблиц в первом write-транзакционном блоке
        let write_txn = db.begin_write().map_err(redb_err)?;
        {
            write_txn
                .open_table(MESSAGES_TIMELINE_TABLE)
                .map_err(redb_err)?;
            write_txn
                .open_table(BLIND_USERNAME_TABLE)
                .map_err(redb_err)?;
            write_txn.open_table(VAULT_BLOBS_TABLE).map_err(redb_err)?;
            write_txn
                .open_table(READ_WATERMARKS_TABLE)
                .map_err(redb_err)?;
            write_txn.open_table(ACCOUNTS_TABLE).map_err(redb_err)?;
            write_txn.open_table(VOICE_CHUNKS_TABLE).map_err(redb_err)?;
            write_txn.open_table(SESSIONS_TABLE).map_err(redb_err)?;
            write_txn.open_table(KEY_PACKAGES_TABLE).map_err(redb_err)?;
            write_txn
                .open_table(SEALED_MAILBOX_TABLE)
                .map_err(redb_err)?;
        }
        write_txn.commit().map_err(redb_err)?;

        let cap = max_l1_entries.clamp(64, 1_000_000);
        Ok(Self {
            db,
            message_commits: group_commit::MessageCommitQueue::default(),
            storage_root_key: Zeroizing::new(storage_root_key),
            max_l1_entries: cap,
            l1_directory_cache: DashMap::with_capacity(cap.min(16_384)),
            l1_vault_cache: DashMap::with_capacity(cap.min(16_384)),
            l1_watermark_cache: DashMap::with_capacity(cap.min(16_384)),
            l1_voice_chunk_cache: DashMap::with_capacity(cap.min(2_048)),
            l1_hits: AtomicU64::new(0),
            l2_reads: AtomicU64::new(0),
            group_commits: AtomicU64::new(0),
            records_written: AtomicU64::new(0),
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

    /// Принудительно очищает весь горячий L1 RAM-кэш (для тестирования вытеснения памяти
    /// и проверки того, что L2 диск прозрачно восстанавливает любые данные).
    pub fn evict_all_l1_caches(&self) {
        self.l1_directory_cache.clear();
        self.l1_vault_cache.clear();
        self.l1_watermark_cache.clear();
        self.l1_voice_chunk_cache.clear();
    }
}

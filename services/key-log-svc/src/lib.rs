//! Открытый журнал ключей на стороне сервера. Как он устроен и что доказывает, описано
//! в `cryptox-keylog`.

mod database;
mod proofs;

pub use proofs::ProofRequest;

use akd::{
    AkdLabel, AkdValue, AzksParallelismConfig, Directory,
    ecvrf::{VRFKeyStorage, VrfError},
    storage::StorageManager,
};
use async_trait::async_trait;
use cryptox_keylog::{LogConfig, LogTree, TreeLeaf, log_label};
use cryptox_proto::{KeyLogEntryProto, PublicKeyBundle, TenantId};
use cryptox_storage::{EncryptedStorageEngine, ServiceKey, StorageError};
use database::LogDatabase;
use ed25519_dalek::SigningKey;
use std::sync::{Arc, PoisonError, RwLock, RwLockReadGuard};
use thiserror::Error;

const ENTRY_PREFIX: u8 = b'e';
const GENERATION_KEY: &[u8] = b"generation";

#[derive(Debug, Error)]
pub enum LogServiceError {
    #[error("каталог ключей: {0}")]
    Directory(String),

    #[error("хранилище журнала: {0}")]
    Storage(#[from] StorageError),

    #[error("журнал ключей поврежден")]
    Corrupted,

    #[error("такого состояния в журнале нет")]
    UnknownEpoch,
}

fn directory_error(e: impl std::fmt::Display) -> LogServiceError {
    LogServiceError::Directory(e.to_string())
}

/// Ключ, которым прячутся имена в журнале.
#[derive(Clone)]
struct VrfKey(ServiceKey);

#[async_trait]
impl VRFKeyStorage for VrfKey {
    async fn retrieve(&self) -> Result<Vec<u8>, VrfError> {
        Ok(self.0.to_vec())
    }
}

/// Долговременные ключи журнала. С новыми приложения откажутся верить серверу.
pub struct KeyLogKeys {
    pub signing: ServiceKey,
    pub vrf: ServiceKey,
}

pub struct KeyLog {
    directory: Directory<LogConfig, LogDatabase, VrfKey>,
    storage: Arc<EncryptedStorageEngine>,
    tenant_id: TenantId,
    signing: SigningKey,
    vrf_public_key: Vec<u8>,
    generation: u64,
    /// Запись держит блокировку до конца: доказательства строятся только по целому каталогу.
    tree: RwLock<LogTree>,
}

fn entry_key(epoch: u64) -> Vec<u8> {
    [&[ENTRY_PREFIX], epoch.to_be_bytes().as_slice()].concat()
}

fn encode_entry(entry: &KeyLogEntryProto) -> Vec<u8> {
    let mut raw = entry.published_at_ms.to_be_bytes().to_vec();
    raw.extend(&entry.directory_root);
    raw
}

fn decode_entry(raw: &[u8]) -> Result<KeyLogEntryProto, LogServiceError> {
    let (time, root) = raw
        .split_first_chunk::<8>()
        .ok_or(LogServiceError::Corrupted)?;
    Ok(KeyLogEntryProto {
        directory_root: root.to_vec(),
        published_at_ms: u64::from_be_bytes(*time),
    })
}

/// Начинает новое поколение журнала. Нужно после восстановления базы из копии: приложения
/// видели более позднее состояние и иначе решили бы, что журнал переписан.
pub fn start_new_generation(
    storage: &EncryptedStorageEngine,
    tenant_id: TenantId,
    now_ms: u64,
) -> Result<(), StorageError> {
    let record = (GENERATION_KEY.to_vec(), now_ms.to_be_bytes().to_vec());
    storage.put_key_log_records(tenant_id, &[record])
}

fn read_generation(
    storage: &EncryptedStorageEngine,
    tenant_id: TenantId,
) -> Result<u64, LogServiceError> {
    match storage.get_key_log_record(tenant_id, GENERATION_KEY)? {
        None => Ok(1),
        Some(raw) => raw
            .as_slice()
            .try_into()
            .map(u64::from_be_bytes)
            .map_err(|_| LogServiceError::Corrupted),
    }
}

impl KeyLog {
    /// `now_ms`: время первой записи, если журнал новый.
    pub fn open(
        storage: Arc<EncryptedStorageEngine>,
        tenant_id: TenantId,
        keys: KeyLogKeys,
        now_ms: u64,
    ) -> Result<Self, LogServiceError> {
        let database = LogDatabase {
            storage: Arc::clone(&storage),
            tenant_id,
        };
        // Без кеша: он запоминает записи до того, как они легли на диск
        let directory = pollster::block_on(Directory::new(
            StorageManager::new_no_cache(database),
            VrfKey(keys.vrf),
            AzksParallelismConfig::disabled(),
        ))
        .map_err(directory_error)?;
        let vrf_public_key = pollster::block_on(directory.get_public_key())
            .map_err(directory_error)?
            .as_bytes()
            .to_vec();
        let mut tree = LogTree::new();
        for raw in storage.scan_key_log(tenant_id, &[ENTRY_PREFIX])? {
            tree.push(TreeLeaf(decode_entry(&raw)?));
        }
        let generation = read_generation(&storage, tenant_id)?;
        let log = Self {
            directory,
            storage,
            tenant_id,
            signing: SigningKey::from_bytes(&keys.signing),
            vrf_public_key,
            generation,
            tree: RwLock::new(tree),
        };
        log.publish(&[], now_ms)?;
        Ok(log)
    }

    /// Добавляет в дерево состояние каталога, которое еще не записано. Больше одного их быть
    /// не может: сервер мог остановиться только между записью каталога и дерева.
    fn catch_up(&self, tree: &mut LogTree, now_ms: u64) -> Result<(), LogServiceError> {
        let state = pollster::block_on(self.directory.get_epoch_hash()).map_err(directory_error)?;
        if tree.len() == state.epoch() + 1 {
            return Ok(());
        }
        if tree.len() != state.epoch() {
            return Err(LogServiceError::Corrupted);
        }
        let entry = KeyLogEntryProto {
            directory_root: state.hash().to_vec(),
            published_at_ms: now_ms,
        };
        let record = (entry_key(state.epoch()), encode_entry(&entry));
        self.storage
            .put_key_log_records(self.tenant_id, &[record])?;
        tree.push(TreeLeaf(entry));
        Ok(())
    }

    /// Записывает ключи людей. Уже записанные пропускает, поэтому повтор безопасен.
    pub fn publish(&self, people: &[PublicKeyBundle], now_ms: u64) -> Result<(), LogServiceError> {
        let mut tree = self.tree.write().unwrap_or_else(PoisonError::into_inner);
        self.catch_up(&mut tree, now_ms)?;
        if people.is_empty() {
            return Ok(());
        }
        let updates = people
            .iter()
            .map(|keys| {
                (
                    AkdLabel(log_label(&keys.tenant_id, &keys.username)),
                    AkdValue(keys.fingerprint().to_vec()),
                )
            })
            .collect();
        pollster::block_on(self.directory.publish(updates)).map_err(directory_error)?;
        self.catch_up(&mut tree, now_ms)
    }

    fn read(&self) -> RwLockReadGuard<'_, LogTree> {
        self.tree.read().unwrap_or_else(PoisonError::into_inner)
    }

    #[must_use]
    pub fn size(&self) -> u64 {
        self.read().len()
    }
}

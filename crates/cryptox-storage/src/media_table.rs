//! Файлы и голосовые: зашифрованные фрагменты и карточка каждого файла.
//!
//! Карточка создается с первым фрагментом. Пока файл не приложен к сообщению, дописывать
//! и удалять его может только владелец, дальше он исчезает только вместе с сообщением.

use crate::{
    EncryptedStorageEngine, StorageError, redb_err,
    tables::{MEDIA_CHUNKS_TABLE, MEDIA_TABLE},
};
use cryptox_proto::{TenantId, UserId};
use prost::Message;
use redb::{ReadableTable, WriteTransaction};
use std::sync::{Arc, atomic::Ordering};

const CHUNK_TAG: &[u8] = b"table:media_chunks_v1:";
const MEDIA_TAG: &[u8] = b"table:media_v1:";
const MAX_CHUNK_BYTES: usize = 262_144;
/// Место, которое занимает на диске любой фрагмент, даже в один байт.
const CHUNK_OVERHEAD_BYTES: u64 = 256;
const MAX_CACHED_CHUNKS: usize = 2_048;
const MAX_CHUNKS_PER_READ: usize = 32;

pub type MediaId = [u8; 16];

#[derive(Clone, PartialEq, Eq, Message)]
pub struct StoredMedia {
    #[prost(bytes = "vec", tag = "1")]
    pub owner_user_id: Vec<u8>,
    #[prost(uint64, tag = "2")]
    pub started_ms: u64,
    #[prost(uint64, tag = "3")]
    pub bytes: u64,
    #[prost(bool, tag = "4")]
    pub is_attached: bool,
}

pub struct NewChunk<'a> {
    pub media_id: MediaId,
    pub index: u32,
    pub data: &'a [u8],
    pub owner: UserId,
    pub now_ms: u64,
    /// Больше этого файл занять не может.
    pub max_media_bytes: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChunkOutcome {
    /// Место, занятое файлом до и после записи.
    Saved {
        before: u64,
        after: u64,
    },
    /// Номер занят чужим или уже отправленным файлом.
    Taken,
    TooLarge,
}

fn chunk_key(tenant_id: TenantId, media_id: MediaId, index: u32) -> [u8; 36] {
    let mut key = [0u8; 36];
    key[..16].copy_from_slice(tenant_id.as_bytes());
    key[16..32].copy_from_slice(&media_id);
    key[32..].copy_from_slice(&index.to_be_bytes());
    key
}

fn media_key(tenant_id: TenantId, media_id: MediaId) -> [u8; 32] {
    let mut key = [0u8; 32];
    key[..16].copy_from_slice(tenant_id.as_bytes());
    key[16..].copy_from_slice(&media_id);
    key
}

impl EncryptedStorageEngine {
    fn read_media(
        &self,
        tenant_id: TenantId,
        table: &impl ReadableTable<[u8; 32], &'static [u8]>,
        key: &[u8; 32],
    ) -> Result<Option<StoredMedia>, StorageError> {
        let Some(sealed) = table.get(key).map_err(redb_err)? else {
            return Ok(None);
        };
        let raw = self.open_disk_record(tenant_id, MEDIA_TAG, key, sealed.value())?;
        StoredMedia::decode(raw.as_slice())
            .map(Some)
            .map_err(|_| StorageError::DiskTamperDetected)
    }

    fn write_media(
        &self,
        tenant_id: TenantId,
        table: &mut redb::Table<'_, [u8; 32], &'static [u8]>,
        key: &[u8; 32],
        media: &StoredMedia,
    ) -> Result<(), StorageError> {
        let sealed = self.seal_disk_record(tenant_id, MEDIA_TAG, key, &media.encode_to_vec())?;
        table.insert(key, sealed.as_slice()).map_err(redb_err)?;
        Ok(())
    }

    /// Записывает фрагмент и карточку файла одной транзакцией. Повтор заменяет фрагмент.
    pub fn put_media_chunk(
        &self,
        tenant_id: TenantId,
        chunk: &NewChunk<'_>,
    ) -> Result<ChunkOutcome, StorageError> {
        if chunk.data.is_empty() || chunk.data.len() > MAX_CHUNK_BYTES {
            return Err(StorageError::InvalidKey("размер фрагмента файла"));
        }
        let key = chunk_key(tenant_id, chunk.media_id, chunk.index);
        let sealed = self.seal_disk_record(tenant_id, CHUNK_TAG, &key, chunk.data)?;
        let owner = chunk.owner.as_bytes().as_slice();

        let txn = self.db.begin_write().map_err(redb_err)?;
        let (before, after) = {
            let mut files = txn.open_table(MEDIA_TABLE).map_err(redb_err)?;
            let mut chunks = txn.open_table(MEDIA_CHUNKS_TABLE).map_err(redb_err)?;
            let file_key = media_key(tenant_id, chunk.media_id);
            let mut media = self
                .read_media(tenant_id, &files, &file_key)?
                .unwrap_or_else(|| StoredMedia {
                    owner_user_id: owner.to_vec(),
                    started_ms: chunk.now_ms,
                    ..StoredMedia::default()
                });
            if media.is_attached || media.owner_user_id != owner {
                return Ok(ChunkOutcome::Taken);
            }
            let replaced = chunks
                .insert(key, sealed.as_slice())
                .map_err(redb_err)?
                .map_or(0, |old| old.value().len() as u64 + CHUNK_OVERHEAD_BYTES);
            let before = media.bytes;
            media.bytes =
                before.saturating_sub(replaced) + sealed.len() as u64 + CHUNK_OVERHEAD_BYTES;
            if media.bytes > chunk.max_media_bytes {
                return Ok(ChunkOutcome::TooLarge);
            }
            self.write_media(tenant_id, &mut files, &file_key, &media)?;
            (before, media.bytes)
        };
        txn.commit().map_err(redb_err)?;

        self.cache_chunk(key, Arc::new(chunk.data.to_vec()));
        self.group_commits.fetch_add(1, Ordering::Relaxed);
        self.records_written.fetch_add(1, Ordering::Relaxed);
        Ok(ChunkOutcome::Saved { before, after })
    }

    fn cache_chunk(&self, key: [u8; 36], data: Arc<Vec<u8>>) {
        if self.l1_media_cache.len() >= MAX_CACHED_CHUNKS {
            // Отдельный `let` освобождает блокировку до `remove`, иначе поток ждал бы сам себя
            let victim = self.l1_media_cache.iter().next().map(|entry| *entry.key());
            if let Some(victim) = victim {
                self.l1_media_cache.remove(&victim);
            }
        }
        self.l1_media_cache.insert(key, data);
    }

    /// Фрагменты с номера `start` по порядку. Второе значение: есть ли еще.
    pub fn fetch_media_chunks(
        &self,
        tenant_id: TenantId,
        media_id: MediaId,
        start: u32,
        limit: usize,
    ) -> Result<(Vec<Vec<u8>>, bool), StorageError> {
        let range =
            chunk_key(tenant_id, media_id, start)..=chunk_key(tenant_id, media_id, u32::MAX);
        let txn = self.db.begin_read().map_err(redb_err)?;
        let table = txn.open_table(MEDIA_CHUNKS_TABLE).map_err(redb_err)?;
        let mut found = table.range(range).map_err(redb_err)?;
        let mut chunks = Vec::new();
        for item in found.by_ref().take(limit.clamp(1, MAX_CHUNKS_PER_READ)) {
            let (key, sealed) = item.map_err(redb_err)?;
            let key = key.value();
            if let Some(cached) = self.l1_media_cache.get(&key) {
                self.l1_hits.fetch_add(1, Ordering::Relaxed);
                chunks.push(cached.as_ref().clone());
                continue;
            }
            self.l2_reads.fetch_add(1, Ordering::Relaxed);
            chunks.push(self.open_disk_record(tenant_id, CHUNK_TAG, &key, sealed.value())?);
        }
        Ok((chunks, found.next().is_some()))
    }

    pub fn get_media(
        &self,
        tenant_id: TenantId,
        media_id: MediaId,
    ) -> Result<Option<StoredMedia>, StorageError> {
        let txn = self.db.begin_read().map_err(redb_err)?;
        let table = txn.open_table(MEDIA_TABLE).map_err(redb_err)?;
        self.read_media(tenant_id, &table, &media_key(tenant_id, media_id))
    }

    /// Карточки всех файлов: по ним при запуске считается занятое место.
    pub fn load_all_media(
        &self,
        tenant_id: TenantId,
    ) -> Result<Vec<(MediaId, StoredMedia)>, StorageError> {
        let range = media_key(tenant_id, [0; 16])..=media_key(tenant_id, [0xFF; 16]);
        let txn = self.db.begin_read().map_err(redb_err)?;
        let table = txn.open_table(MEDIA_TABLE).map_err(redb_err)?;
        let mut all = Vec::new();
        for item in table.range(range).map_err(redb_err)? {
            let (key, sealed) = item.map_err(redb_err)?;
            let key = key.value();
            let raw = self.open_disk_record(tenant_id, MEDIA_TAG, &key, sealed.value())?;
            let media = StoredMedia::decode(raw.as_slice())
                .map_err(|_| StorageError::DiskTamperDetected)?;
            let mut id = [0; 16];
            id.copy_from_slice(&key[16..]);
            all.push((id, media));
        }
        Ok(all)
    }

    /// Прикладывает файлы к сообщению `sender`. `false`: какой-то из них чужой, уже приложен
    /// или его нет, тогда ничего не меняется.
    pub(crate) fn attach_media(
        &self,
        txn: &WriteTransaction,
        tenant_id: TenantId,
        sender: &[u8],
        media_ids: &[MediaId],
    ) -> Result<bool, StorageError> {
        if media_ids.is_empty() {
            return Ok(true);
        }
        let mut table = txn.open_table(MEDIA_TABLE).map_err(redb_err)?;
        let mut found = Vec::new();
        for id in media_ids {
            let key = media_key(tenant_id, *id);
            match self.read_media(tenant_id, &table, &key)? {
                Some(media) if !media.is_attached && media.owner_user_id == sender => {
                    found.push((key, media));
                }
                _ => return Ok(false),
            }
        }
        for (key, mut media) in found {
            media.is_attached = true;
            self.write_media(tenant_id, &mut table, &key, &media)?;
        }
        Ok(true)
    }

    /// Удаляет файл вместе с карточкой внутри чужой транзакции.
    pub(crate) fn remove_media(
        &self,
        txn: &WriteTransaction,
        tenant_id: TenantId,
        media_id: MediaId,
    ) -> Result<Option<StoredMedia>, StorageError> {
        let key = media_key(tenant_id, media_id);
        let mut files = txn.open_table(MEDIA_TABLE).map_err(redb_err)?;
        let media = self.read_media(tenant_id, &files, &key)?;
        files.remove(key).map_err(redb_err)?;
        let range = chunk_key(tenant_id, media_id, 0)..=chunk_key(tenant_id, media_id, u32::MAX);
        txn.open_table(MEDIA_CHUNKS_TABLE)
            .map_err(redb_err)?
            .retain_in(range, |_, _| false)
            .map_err(redb_err)?;
        Ok(media)
    }

    /// Место этих файлов внутри базы освободилось.
    pub(crate) fn note_removed<'a>(&self, files: impl Iterator<Item = &'a StoredMedia>) {
        let bytes = files.map(|media| media.bytes).sum();
        self.removed_bytes.fetch_add(bytes, Ordering::Relaxed);
    }

    pub(crate) fn forget_cached_media(&self, tenant_id: TenantId, media_id: MediaId) {
        let prefix = media_key(tenant_id, media_id);
        self.l1_media_cache
            .retain(|key, _| !key.starts_with(&prefix));
    }

    /// Удаляет загрузку, которая так и не стала сообщением. `None`: такой нет, она чужая или
    /// уже отправлена.
    pub fn discard_media(
        &self,
        tenant_id: TenantId,
        media_id: MediaId,
        owner: UserId,
    ) -> Result<Option<StoredMedia>, StorageError> {
        let txn = self.db.begin_write().map_err(redb_err)?;
        let media = self.remove_media(&txn, tenant_id, media_id)?;
        let is_own = media
            .as_ref()
            .is_some_and(|media| !media.is_attached && media.owner_user_id == owner.as_bytes());
        if !is_own {
            txn.abort().map_err(redb_err)?;
            return Ok(None);
        }
        txn.commit().map_err(redb_err)?;
        self.note_removed(media.iter());
        self.forget_cached_media(tenant_id, media_id);
        Ok(media)
    }
}

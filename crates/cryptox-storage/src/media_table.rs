//! Зашифрованные фрагменты голосовых и вложений.

use crate::tables::VOICE_CHUNKS_TABLE;
use crate::{EncryptedStorageEngine, StorageError, redb_err};
use cryptox_proto::TenantId;
use redb::ReadableTable;
use std::sync::{Arc, atomic::Ordering};

impl EncryptedStorageEngine {
    #[must_use]
    pub fn compute_voice_chunk_key(
        tenant_id: TenantId,
        media_id: [u8; 16],
        chunk_index: u32,
    ) -> [u8; 36] {
        let mut key = [0u8; 36];
        key[..16].copy_from_slice(tenant_id.as_bytes());
        key[16..32].copy_from_slice(&media_id);
        key[32..36].copy_from_slice(&chunk_index.to_be_bytes());
        key
    }

    /// Записывает один зашифрованный чанк голосового сообщения (до 64 КБ) в B+Tree на диск (`AES-256-GCM`)
    /// и кладёт его в горячий L1-кэш для мгновенного воспроизведения.
    pub fn put_voice_chunk(
        &self,
        tenant_id: TenantId,
        media_id: [u8; 16],
        chunk_index: u32,
        encrypted_chunk: &[u8],
    ) -> Result<(), StorageError> {
        if encrypted_chunk.is_empty() || encrypted_chunk.len() > 262_144 {
            return Err(StorageError::InvalidKey("invalid voice chunk byte length"));
        }
        let key = Self::compute_voice_chunk_key(tenant_id, media_id, chunk_index);
        let sealed =
            self.seal_disk_record(tenant_id, b"table:voice_chunks_v1:", &key, encrypted_chunk)?;

        let write_txn = self.db.begin_write().map_err(redb_err)?;
        {
            let mut table = write_txn.open_table(VOICE_CHUNKS_TABLE).map_err(redb_err)?;
            table.insert(key, sealed.as_slice()).map_err(redb_err)?;
        }
        write_txn.commit().map_err(redb_err)?;

        if self.l1_voice_chunk_cache.len() >= 2_048 {
            // Отдельный `let` освобождает блокировку шарда до `.remove()`, иначе поток блокирует сам себя
            let victim_key = self.l1_voice_chunk_cache.iter().next().map(|r| *r.key());
            if let Some(k) = victim_key {
                self.l1_voice_chunk_cache.remove(&k);
            }
        }
        self.l1_voice_chunk_cache
            .insert(key, Arc::new(encrypted_chunk.to_vec()));

        self.group_commits.fetch_add(1, Ordering::Relaxed);
        self.records_written.fetch_add(1, Ordering::Relaxed);
        Ok(())
    }

    /// Читает последовательный диапазон чанков `start_chunk .. start_chunk + limit` за один B+Tree проход O(log N).
    /// Возвращает `(chunks, has_more)`.
    pub fn fetch_voice_chunks_range(
        &self,
        tenant_id: TenantId,
        media_id: [u8; 16],
        start_chunk: u32,
        limit: usize,
    ) -> Result<(Vec<Vec<u8>>, bool), StorageError> {
        let capped_limit = limit.clamp(1, 32);
        let lower_bound = Self::compute_voice_chunk_key(tenant_id, media_id, start_chunk);
        let upper_bound = Self::compute_voice_chunk_key(tenant_id, media_id, u32::MAX);

        let read_txn = self.db.begin_read().map_err(redb_err)?;
        let table = read_txn.open_table(VOICE_CHUNKS_TABLE).map_err(redb_err)?;

        let range_iter = table.range(lower_bound..=upper_bound).map_err(redb_err)?;

        let mut chunks = Vec::with_capacity(capped_limit);
        let mut has_more = false;

        for (idx, item) in range_iter.enumerate() {
            if idx == capped_limit {
                has_more = true;
                break;
            }
            let (k_guard, v_guard) = item.map_err(redb_err)?;
            let k_val = k_guard.value();
            if let Some(hit) = self.l1_voice_chunk_cache.get(&k_val) {
                self.l1_hits.fetch_add(1, Ordering::Relaxed);
                chunks.push(hit.value().as_ref().clone());
                continue;
            }
            self.l2_reads.fetch_add(1, Ordering::Relaxed);
            let opened = self.open_disk_record(
                tenant_id,
                b"table:voice_chunks_v1:",
                &k_val,
                v_guard.value(),
            )?;
            if self.l1_voice_chunk_cache.len() < 2_048 {
                self.l1_voice_chunk_cache
                    .insert(k_val, Arc::new(opened.clone()));
            }
            chunks.push(opened);
        }

        Ok((chunks, has_more))
    }

    /// Физически удаляет все чанки голосового сообщения с диска `redb` и из L1-кэша
    /// (вызывается при отмене записи урны или при удалении сообщения для всех).
    pub fn delete_voice_media(
        &self,
        tenant_id: TenantId,
        media_id: [u8; 16],
    ) -> Result<u32, StorageError> {
        let lower_bound = Self::compute_voice_chunk_key(tenant_id, media_id, 0);
        let upper_bound = Self::compute_voice_chunk_key(tenant_id, media_id, u32::MAX);

        let write_txn = self.db.begin_write().map_err(redb_err)?;
        let mut removed_keys: Vec<[u8; 36]> = Vec::new();
        {
            let mut table = write_txn.open_table(VOICE_CHUNKS_TABLE).map_err(redb_err)?;
            {
                let iter = table.range(lower_bound..=upper_bound).map_err(redb_err)?;
                for item in iter {
                    let (k_guard, _) = item.map_err(redb_err)?;
                    removed_keys.push(k_guard.value());
                }
            }
            for k in &removed_keys {
                let _ = table.remove(k).map_err(redb_err)?;
            }
        }
        write_txn.commit().map_err(redb_err)?;

        for k in &removed_keys {
            self.l1_voice_chunk_cache.remove(k);
        }
        Ok(removed_keys.len() as u32)
    }
}

#[cfg(test)]
mod voice_chunk_tests {
    use super::*;
    use cryptox_proto::MessageId;

    #[test]
    fn test_voice_chunks_ordered_range_and_delete() -> Result<(), StorageError> {
        let mut tmp_path = std::env::temp_dir();
        let rnd_id = MessageId::new_v7();
        let suffix: String = rnd_id
            .as_bytes()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        tmp_path.push(format!("cryptox_voice_test_{suffix}.redb"));
        let engine = EncryptedStorageEngine::open_or_create(&tmp_path, [0x42u8; 32], 128)?;
        let tenant = TenantId::new_v7();
        let media_id = *MessageId::new_v7().as_bytes();

        engine.put_voice_chunk(tenant, media_id, 0, b"chunk-0-opus-header")?;
        engine.put_voice_chunk(tenant, media_id, 1, b"chunk-1-audio-frames")?;
        engine.put_voice_chunk(tenant, media_id, 2, b"chunk-2-tail")?;

        engine.evict_all_l1_caches();

        let (first_two, has_more) = engine.fetch_voice_chunks_range(tenant, media_id, 0, 2)?;
        assert_eq!(first_two.len(), 2);
        assert!(has_more);
        assert_eq!(first_two[0], b"chunk-0-opus-header");
        assert_eq!(first_two[1], b"chunk-1-audio-frames");

        let (tail, tail_more) = engine.fetch_voice_chunks_range(tenant, media_id, 2, 2)?;
        assert_eq!(tail.len(), 1);
        assert!(!tail_more);
        assert_eq!(tail[0], b"chunk-2-tail");

        let deleted = engine.delete_voice_media(tenant, media_id)?;
        assert_eq!(deleted, 3);

        let (after_del, _) = engine.fetch_voice_chunks_range(tenant, media_id, 0, 10)?;
        assert!(after_del.is_empty());

        drop(engine);
        let _ = std::fs::remove_file(tmp_path);
        Ok(())
    }
}

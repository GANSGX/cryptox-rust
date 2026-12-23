//! Карточки сотрудников под слепым индексом.

use crate::tables::BLIND_USERNAME_TABLE;
use crate::{EncryptedStorageEngine, StorageError, redb_err};
use cryptox_proto::{DirectoryEntryProto, TenantId};
use prost::Message;
use std::sync::{Arc, atomic::Ordering};
use zeroize::Zeroizing;

impl EncryptedStorageEngine {
    /// Пакетно сохраняет карточки сотрудников на диск под **Слепым Индексом (`BlindUsernameIndex`)**
    /// и обновляет горячий L1-кэш.
    pub fn put_directory_entries_batch(
        &self,
        entries: &[DirectoryEntryProto],
    ) -> Result<(), StorageError> {
        if entries.is_empty() {
            return Ok(());
        }

        let write_txn = self.db.begin_write().map_err(redb_err)?;
        {
            let mut table = write_txn
                .open_table(BLIND_USERNAME_TABLE)
                .map_err(redb_err)?;

            for entry in entries {
                let tenant_id = TenantId::from_slice(&entry.tenant_id)?;
                let blind_key = self.compute_blind_username_key(tenant_id, &entry.username)?;
                let raw_proto = Zeroizing::new(entry.encode_to_vec());
                let sealed = self.seal_disk_record(
                    tenant_id,
                    b"table:blind_username_idx_v1:",
                    &blind_key,
                    &raw_proto,
                )?;

                table
                    .insert(blind_key, sealed.as_slice())
                    .map_err(redb_err)?;

                if self.l1_directory_cache.len() >= self.max_l1_entries {
                    // ВАЖНО: выносим `victim_key` в отдельный `let ...;`, чтобы read-lock шарда `DashMap::iter()`
                    // гарантированно освободился ДО вызова `.remove()` (иначе в Rust 2024 `if let` держит временный guard -> Deadlock!).
                    let victim_key = self.l1_directory_cache.iter().next().map(|r| *r.key());
                    if let Some(k) = victim_key {
                        self.l1_directory_cache.remove(&k);
                    }
                }
                self.l1_directory_cache
                    .insert(blind_key, Arc::new(entry.clone()));
            }
        }
        write_txn.commit().map_err(redb_err)?;

        self.group_commits.fetch_add(1, Ordering::Relaxed);
        self.records_written
            .fetch_add(entries.len() as u64, Ordering::Relaxed);
        Ok(())
    }

    /// Ищет карточку сотрудника по `@username`:
    /// 1) Сначала за O(1) проверяет горячий L1 RAM-кэш по 48-байтному слепому ключу;
    /// 2) При промахе (`Cache Miss`) читает с диска `redb`, проверяет тег `AES-256-GCM + AAD`,
    ///    расшифровывает и прогревает L1-кэш!
    pub fn get_directory_entry_by_username(
        &self,
        tenant_id: TenantId,
        username: &str,
    ) -> Result<Option<Arc<DirectoryEntryProto>>, StorageError> {
        let blind_key = self.compute_blind_username_key(tenant_id, username)?;

        // Fast-path: L1 RAM Cache
        if let Some(hit) = self.l1_directory_cache.get(&blind_key) {
            self.l1_hits.fetch_add(1, Ordering::Relaxed);
            return Ok(Some(hit.value().clone()));
        }

        // Slow-path: L2 Encrypted Disk B+Tree
        self.l2_reads.fetch_add(1, Ordering::Relaxed);
        let read_txn = self.db.begin_read().map_err(redb_err)?;
        let table = read_txn
            .open_table(BLIND_USERNAME_TABLE)
            .map_err(redb_err)?;

        let Some(guard) = table.get(blind_key).map_err(redb_err)? else {
            return Ok(None);
        };

        let decrypted = Zeroizing::new(self.open_disk_record(
            tenant_id,
            b"table:blind_username_idx_v1:",
            &blind_key,
            guard.value(),
        )?);
        let entry = DirectoryEntryProto::decode(decrypted.as_slice())
            .map_err(|_| StorageError::DiskTamperDetected)?;
        let arc_entry = Arc::new(entry);

        if self.l1_directory_cache.len() < self.max_l1_entries {
            self.l1_directory_cache.insert(blind_key, arc_entry.clone());
        }
        Ok(Some(arc_entry))
    }
}

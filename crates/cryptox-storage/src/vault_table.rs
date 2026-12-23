//! Облачные сейфы ключей.

use crate::tables::VAULT_BLOBS_TABLE;
use crate::{EncryptedStorageEngine, StorageError, redb_err};
use cryptox_proto::{EncryptedVaultBlob, TenantId, UserId};
use prost::Message;
use std::sync::{Arc, atomic::Ordering};

impl EncryptedStorageEngine {
    pub fn put_vault_blob(&self, blob: &EncryptedVaultBlob) -> Result<(), StorageError> {
        let tenant_id = TenantId::from_slice(&blob.tenant_id)?;
        let user_id = UserId::from_slice(&blob.user_id)?;

        let mut key = [0u8; 32];
        key[..16].copy_from_slice(tenant_id.as_bytes());
        key[16..32].copy_from_slice(user_id.as_bytes());

        let raw = blob.encode_to_vec();
        let sealed = self.seal_disk_record(tenant_id, b"table:vault_blobs_v1:", &key, &raw)?;

        let write_txn = self.db.begin_write().map_err(redb_err)?;
        {
            let mut table = write_txn.open_table(VAULT_BLOBS_TABLE).map_err(redb_err)?;
            table.insert(key, sealed.as_slice()).map_err(redb_err)?;
        }
        write_txn.commit().map_err(redb_err)?;

        if self.l1_vault_cache.len() >= self.max_l1_entries {
            let victim_key = self.l1_vault_cache.iter().next().map(|r| *r.key());
            if let Some(k) = victim_key {
                self.l1_vault_cache.remove(&k);
            }
        }
        self.l1_vault_cache.insert(key, Arc::new(blob.clone()));
        self.group_commits.fetch_add(1, Ordering::Relaxed);
        self.records_written.fetch_add(1, Ordering::Relaxed);
        Ok(())
    }

    pub fn get_vault_blob(
        &self,
        tenant_id: TenantId,
        user_id: UserId,
    ) -> Result<Option<Arc<EncryptedVaultBlob>>, StorageError> {
        let mut key = [0u8; 32];
        key[..16].copy_from_slice(tenant_id.as_bytes());
        key[16..32].copy_from_slice(user_id.as_bytes());

        if let Some(hit) = self.l1_vault_cache.get(&key) {
            self.l1_hits.fetch_add(1, Ordering::Relaxed);
            return Ok(Some(hit.value().clone()));
        }

        self.l2_reads.fetch_add(1, Ordering::Relaxed);
        let read_txn = self.db.begin_read().map_err(redb_err)?;
        let table = read_txn.open_table(VAULT_BLOBS_TABLE).map_err(redb_err)?;

        let Some(guard) = table.get(key).map_err(redb_err)? else {
            return Ok(None);
        };

        let decrypted =
            self.open_disk_record(tenant_id, b"table:vault_blobs_v1:", &key, guard.value())?;
        let blob = EncryptedVaultBlob::decode(decrypted.as_slice())
            .map_err(|_| StorageError::DiskTamperDetected)?;
        let arc_blob = Arc::new(blob);
        self.l1_vault_cache.insert(key, arc_blob.clone());
        Ok(Some(arc_blob))
    }
}

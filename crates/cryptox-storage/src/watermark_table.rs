//! Отметки прочтения.

use crate::tables::READ_WATERMARKS_TABLE;
use crate::{EncryptedStorageEngine, StorageError, redb_err};
use cryptox_proto::{ChannelId, ReadReceiptWatermarkProto, TenantId, UserId};
use prost::Message;
use std::sync::atomic::Ordering;

impl EncryptedStorageEngine {
    pub fn flush_watermarks_batch(
        &self,
        watermarks: &[ReadReceiptWatermarkProto],
    ) -> Result<(), StorageError> {
        if watermarks.is_empty() {
            return Ok(());
        }

        let write_txn = self.db.begin_write().map_err(redb_err)?;
        {
            let mut table = write_txn
                .open_table(READ_WATERMARKS_TABLE)
                .map_err(redb_err)?;

            for wm in watermarks {
                let tenant_id = TenantId::from_slice(&wm.tenant_id)?;
                let channel_id = ChannelId::from_slice(&wm.channel_id)?;
                let user_id = UserId::from_slice(&wm.user_id)?;

                let mut key = [0u8; 48];
                key[..16].copy_from_slice(tenant_id.as_bytes());
                key[16..32].copy_from_slice(channel_id.as_bytes());
                key[32..48].copy_from_slice(user_id.as_bytes());

                let raw = wm.encode_to_vec();
                let sealed =
                    self.seal_disk_record(tenant_id, b"table:read_watermarks_v1:", &key, &raw)?;
                table.insert(key, sealed.as_slice()).map_err(redb_err)?;

                if self.l1_watermark_cache.len() >= self.max_l1_entries {
                    let victim_key = self.l1_watermark_cache.iter().next().map(|r| *r.key());
                    if let Some(k) = victim_key {
                        self.l1_watermark_cache.remove(&k);
                    }
                }
                self.l1_watermark_cache.insert(key, wm.clone());
            }
        }
        write_txn.commit().map_err(redb_err)?;

        self.group_commits.fetch_add(1, Ordering::Relaxed);
        self.records_written
            .fetch_add(watermarks.len() as u64, Ordering::Relaxed);
        Ok(())
    }

    pub fn get_read_watermark(
        &self,
        tenant_id: TenantId,
        channel_id: ChannelId,
        user_id: UserId,
    ) -> Result<Option<ReadReceiptWatermarkProto>, StorageError> {
        let mut key = [0u8; 48];
        key[..16].copy_from_slice(tenant_id.as_bytes());
        key[16..32].copy_from_slice(channel_id.as_bytes());
        key[32..48].copy_from_slice(user_id.as_bytes());

        if let Some(hit) = self.l1_watermark_cache.get(&key) {
            self.l1_hits.fetch_add(1, Ordering::Relaxed);
            return Ok(Some(hit.value().clone()));
        }

        self.l2_reads.fetch_add(1, Ordering::Relaxed);
        let read_txn = self.db.begin_read().map_err(redb_err)?;
        let table = read_txn
            .open_table(READ_WATERMARKS_TABLE)
            .map_err(redb_err)?;

        let Some(guard) = table.get(key).map_err(redb_err)? else {
            return Ok(None);
        };

        let raw =
            self.open_disk_record(tenant_id, b"table:read_watermarks_v1:", &key, guard.value())?;
        let wm = ReadReceiptWatermarkProto::decode(raw.as_slice())
            .map_err(|_| StorageError::DiskTamperDetected)?;
        self.l1_watermark_cache.insert(key, wm.clone());
        Ok(Some(wm))
    }
}

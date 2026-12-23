//! Список чатов каждого человека.

use crate::{EncryptedStorageEngine, StorageError, redb_err, tables::CHATS_TABLE};
use cryptox_proto::{TenantId, UserId};
use redb::ReadableTable;

const TABLE_TAG: &[u8] = b"table:chats_v1:";

fn chat_key(tenant_id: TenantId, owner: UserId, partner: UserId) -> [u8; 48] {
    let mut key = [0u8; 48];
    key[..16].copy_from_slice(tenant_id.as_bytes());
    key[16..32].copy_from_slice(owner.as_bytes());
    key[32..].copy_from_slice(partner.as_bytes());
    key
}

impl EncryptedStorageEngine {
    /// Добавляет чат в список обоих участников.
    pub fn put_chat(
        &self,
        tenant_id: TenantId,
        first: UserId,
        second: UserId,
    ) -> Result<(), StorageError> {
        let txn = self.db.begin_write().map_err(redb_err)?;
        {
            let mut table = txn.open_table(CHATS_TABLE).map_err(redb_err)?;
            for (owner, partner) in [(first, second), (second, first)] {
                let key = chat_key(tenant_id, owner, partner);
                let sealed = self.seal_disk_record(tenant_id, TABLE_TAG, &key, &[])?;
                table.insert(key, sealed.as_slice()).map_err(redb_err)?;
            }
        }
        txn.commit().map_err(redb_err)
    }

    /// Все пары «человек и его собеседник».
    pub fn load_all_chats(
        &self,
        tenant_id: TenantId,
    ) -> Result<Vec<(UserId, UserId)>, StorageError> {
        let txn = self.db.begin_read().map_err(redb_err)?;
        let table = txn.open_table(CHATS_TABLE).map_err(redb_err)?;
        let mut chats = Vec::new();
        for item in table.iter().map_err(redb_err)? {
            let (key, sealed) = item.map_err(redb_err)?;
            let key = key.value();
            if key[..16] != *tenant_id.as_bytes() {
                continue;
            }
            self.open_disk_record(tenant_id, TABLE_TAG, &key, sealed.value())?;
            chats.push((
                UserId::from_slice(&key[16..32])?,
                UserId::from_slice(&key[32..])?,
            ));
        }
        Ok(chats)
    }
}

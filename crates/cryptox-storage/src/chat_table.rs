//! Список чатов каждого человека и отметка, писал ли он туда сам.

use crate::{EncryptedStorageEngine, StorageError, redb_err, tables::CHATS_TABLE};
use cryptox_proto::{TenantId, UserId};
use redb::ReadableTable;

const TABLE_TAG: &[u8] = b"table:chats_v1:";

/// Значение записи, если владелец сам писал в этот чат.
const HAS_WRITTEN: &[u8] = &[1];

/// Чат в списке одного из участников.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SavedChat {
    pub owner: UserId,
    pub partner: UserId,
    /// Владелец сам писал в этот чат.
    pub has_written: bool,
}

fn chat_key(tenant_id: TenantId, owner: UserId, partner: UserId) -> [u8; 48] {
    let mut key = [0u8; 48];
    key[..16].copy_from_slice(tenant_id.as_bytes());
    key[16..32].copy_from_slice(owner.as_bytes());
    key[32..].copy_from_slice(partner.as_bytes());
    key
}

impl EncryptedStorageEngine {
    /// Добавляет чат в список обоих участников и отмечает, что `writer` в него писал.
    pub fn put_chat(
        &self,
        tenant_id: TenantId,
        writer: UserId,
        reader: UserId,
    ) -> Result<(), StorageError> {
        let txn = self.db.begin_write().map_err(redb_err)?;
        {
            let mut table = txn.open_table(CHATS_TABLE).map_err(redb_err)?;
            let written = chat_key(tenant_id, writer, reader);
            let sealed = self.seal_disk_record(tenant_id, TABLE_TAG, &written, HAS_WRITTEN)?;
            table.insert(written, sealed.as_slice()).map_err(redb_err)?;
            // Читатель мог писать раньше, его отметку не трогаем
            let received = chat_key(tenant_id, reader, writer);
            if table.get(received).map_err(redb_err)?.is_none() {
                let sealed = self.seal_disk_record(tenant_id, TABLE_TAG, &received, &[])?;
                table
                    .insert(received, sealed.as_slice())
                    .map_err(redb_err)?;
            }
        }
        txn.commit().map_err(redb_err)
    }

    /// Списки чатов всех людей.
    pub fn load_all_chats(&self, tenant_id: TenantId) -> Result<Vec<SavedChat>, StorageError> {
        let txn = self.db.begin_read().map_err(redb_err)?;
        let table = txn.open_table(CHATS_TABLE).map_err(redb_err)?;
        let mut chats = Vec::new();
        for item in table.iter().map_err(redb_err)? {
            let (key, sealed) = item.map_err(redb_err)?;
            let key = key.value();
            if key[..16] != *tenant_id.as_bytes() {
                continue;
            }
            let value = self.open_disk_record(tenant_id, TABLE_TAG, &key, sealed.value())?;
            chats.push(SavedChat {
                owner: UserId::from_slice(&key[16..32])?,
                partner: UserId::from_slice(&key[32..])?,
                has_written: value.as_slice() == HAS_WRITTEN,
            });
        }
        Ok(chats)
    }
}

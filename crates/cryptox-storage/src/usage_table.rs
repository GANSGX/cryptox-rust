//! Сколько места занимают сообщения каждого человека и созданные им ключи чатов. Меняется в той же транзакции, что и сами
//! сообщения, поэтому после сбоя не расходится с ними.

use crate::{EncryptedStorageEngine, StorageError, redb_err, tables::MESSAGE_BYTES_TABLE};
use cryptox_proto::{TenantId, UserId};
use redb::{ReadableTable, WriteTransaction};

const TABLE_TAG: &[u8] = b"table:message_bytes_v1:";

fn owner_key(tenant_id: TenantId, user_id: UserId) -> [u8; 32] {
    let mut key = [0u8; 32];
    key[..16].copy_from_slice(tenant_id.as_bytes());
    key[16..].copy_from_slice(user_id.as_bytes());
    key
}

/// Место одной записи вместе с ее ключом в таблице.
pub(crate) const fn row_bytes(key: &[u8], sealed: &[u8]) -> u64 {
    (key.len() + sealed.len()) as u64
}

impl EncryptedStorageEngine {
    fn read_message_bytes(
        &self,
        table: &impl ReadableTable<[u8; 32], &'static [u8]>,
        tenant_id: TenantId,
        key: &[u8; 32],
    ) -> Result<u64, StorageError> {
        let Some(sealed) = table.get(key).map_err(redb_err)? else {
            return Ok(0);
        };
        let raw = self.open_disk_record(tenant_id, TABLE_TAG, key, sealed.value())?;
        let bytes = raw.as_slice().try_into();
        bytes
            .map(u64::from_be_bytes)
            .map_err(|_| StorageError::DiskTamperDetected)
    }

    /// Сколько места занимают сообщения и ключи чатов, которые создал этот человек.
    pub fn message_bytes(&self, tenant_id: TenantId, user_id: UserId) -> Result<u64, StorageError> {
        let txn = self.db.begin_read().map_err(redb_err)?;
        let table = txn.open_table(MESSAGE_BYTES_TABLE).map_err(redb_err)?;
        self.read_message_bytes(&table, tenant_id, &owner_key(tenant_id, user_id))
    }

    pub(crate) fn count_message_bytes(
        &self,
        txn: &WriteTransaction,
        tenant_id: TenantId,
        sender: &[u8],
        removed: u64,
        added: u64,
    ) -> Result<(), StorageError> {
        let key = owner_key(tenant_id, UserId::from_slice(sender)?);
        let mut table = txn.open_table(MESSAGE_BYTES_TABLE).map_err(redb_err)?;
        let before = self.read_message_bytes(&table, tenant_id, &key)?;
        let after = before.saturating_sub(removed).saturating_add(added);
        let sealed = self.seal_disk_record(tenant_id, TABLE_TAG, &key, &after.to_be_bytes())?;
        table.insert(key, sealed.as_slice()).map_err(redb_err)?;
        Ok(())
    }
}

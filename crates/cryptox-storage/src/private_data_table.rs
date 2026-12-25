//! Личные данные аккаунта. Шифруются на устройстве, общие для всех устройств владельца.

use crate::{EncryptedStorageEngine, StorageError, redb_err, tables::PRIVATE_DATA_TABLE};
use cryptox_proto::{EncryptedVaultBlob, TenantId, UserId};
use prost::Message;
use redb::{ReadableTable, WriteTransaction};

const TABLE_TAG: &[u8] = b"table:private_data_v1:";

fn owner_key(tenant_id: TenantId, user_id: UserId) -> [u8; 32] {
    let mut key = [0u8; 32];
    key[..16].copy_from_slice(tenant_id.as_bytes());
    key[16..].copy_from_slice(user_id.as_bytes());
    key
}

impl EncryptedStorageEngine {
    fn read_private_data(
        &self,
        table: &impl ReadableTable<[u8; 32], &'static [u8]>,
        tenant_id: TenantId,
        key: &[u8; 32],
    ) -> Result<Option<EncryptedVaultBlob>, StorageError> {
        let Some(sealed) = table.get(key).map_err(redb_err)? else {
            return Ok(None);
        };
        let raw = self.open_disk_record(tenant_id, TABLE_TAG, key, sealed.value())?;
        EncryptedVaultBlob::decode(raw.as_slice())
            .map(Some)
            .map_err(|_| StorageError::DiskTamperDetected)
    }

    /// Сохраняет следующую версию. Если другое устройство успело раньше, запись не меняется.
    /// Возвращает то, что теперь лежит на сервере.
    pub fn store_private_data(
        &self,
        blob: &EncryptedVaultBlob,
    ) -> Result<EncryptedVaultBlob, StorageError> {
        let txn = self.db.begin_write().map_err(redb_err)?;
        let saved = self.write_private_data(&txn, blob)?;
        txn.commit().map_err(redb_err)?;
        Ok(saved)
    }

    pub(crate) fn write_private_data(
        &self,
        txn: &WriteTransaction,
        blob: &EncryptedVaultBlob,
    ) -> Result<EncryptedVaultBlob, StorageError> {
        let tenant_id = TenantId::from_slice(&blob.tenant_id)?;
        let key = owner_key(tenant_id, UserId::from_slice(&blob.user_id)?);
        let table = txn.open_table(PRIVATE_DATA_TABLE).map_err(redb_err)?;
        let current = self.read_private_data(&table, tenant_id, &key)?;
        let version = current.as_ref().map_or(0, |saved| saved.vault_version);
        if blob.vault_version != version.saturating_add(1) {
            return current.ok_or(StorageError::InvalidKey("версия личных данных"));
        }
        drop(table);
        self.reset_private_data(txn, blob)?;
        Ok(blob.clone())
    }

    /// Записывает личные данные поверх любых прежних.
    pub(crate) fn reset_private_data(
        &self,
        txn: &WriteTransaction,
        blob: &EncryptedVaultBlob,
    ) -> Result<(), StorageError> {
        let tenant_id = TenantId::from_slice(&blob.tenant_id)?;
        let key = owner_key(tenant_id, UserId::from_slice(&blob.user_id)?);
        let sealed = self.seal_disk_record(tenant_id, TABLE_TAG, &key, &blob.encode_to_vec())?;
        let mut table = txn.open_table(PRIVATE_DATA_TABLE).map_err(redb_err)?;
        table.insert(key, sealed.as_slice()).map_err(redb_err)?;
        Ok(())
    }

    pub fn get_private_data(
        &self,
        tenant_id: TenantId,
        user_id: UserId,
    ) -> Result<Option<EncryptedVaultBlob>, StorageError> {
        let txn = self.db.begin_read().map_err(redb_err)?;
        let table = txn.open_table(PRIVATE_DATA_TABLE).map_err(redb_err)?;
        self.read_private_data(&table, tenant_id, &owner_key(tenant_id, user_id))
    }
}

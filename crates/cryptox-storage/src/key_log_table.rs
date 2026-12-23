//! Записи открытого журнала ключей. Что в них лежит, знает сервис журнала.

use crate::{EncryptedStorageEngine, StorageError, redb_err, tables::KEY_LOG_TABLE};
use cryptox_proto::TenantId;

const TABLE_TAG: &[u8] = b"table:key_log_v1:";

fn record_key(tenant_id: TenantId, key: &[u8]) -> Vec<u8> {
    [tenant_id.as_bytes().as_slice(), key].concat()
}

impl EncryptedStorageEngine {
    /// Сохраняет записи одной транзакцией: журнал не может остаться записанным наполовину.
    pub fn put_key_log_records(
        &self,
        tenant_id: TenantId,
        records: &[(Vec<u8>, Vec<u8>)],
    ) -> Result<(), StorageError> {
        let txn = self.db.begin_write().map_err(redb_err)?;
        {
            let mut table = txn.open_table(KEY_LOG_TABLE).map_err(redb_err)?;
            for (key, value) in records {
                let key = record_key(tenant_id, key);
                let sealed = self.seal_disk_record(tenant_id, TABLE_TAG, &key, value)?;
                table
                    .insert(key.as_slice(), sealed.as_slice())
                    .map_err(redb_err)?;
            }
        }
        txn.commit().map_err(redb_err)
    }

    pub fn get_key_log_record(
        &self,
        tenant_id: TenantId,
        key: &[u8],
    ) -> Result<Option<Vec<u8>>, StorageError> {
        let key = record_key(tenant_id, key);
        let txn = self.db.begin_read().map_err(redb_err)?;
        let table = txn.open_table(KEY_LOG_TABLE).map_err(redb_err)?;
        table
            .get(key.as_slice())
            .map_err(redb_err)?
            .map(|sealed| self.open_disk_record(tenant_id, TABLE_TAG, &key, sealed.value()))
            .transpose()
    }

    /// Все записи, ключ которых начинается с `prefix`, по порядку.
    pub fn scan_key_log(
        &self,
        tenant_id: TenantId,
        prefix: &[u8],
    ) -> Result<Vec<Vec<u8>>, StorageError> {
        let prefix = record_key(tenant_id, prefix);
        let txn = self.db.begin_read().map_err(redb_err)?;
        let table = txn.open_table(KEY_LOG_TABLE).map_err(redb_err)?;
        let mut found = Vec::new();
        for item in table.range(prefix.as_slice()..).map_err(redb_err)? {
            let (key, sealed) = item.map_err(redb_err)?;
            if !key.value().starts_with(&prefix) {
                break;
            }
            found.push(self.open_disk_record(tenant_id, TABLE_TAG, key.value(), sealed.value())?);
        }
        Ok(found)
    }

    /// Номер человека в журнале на диске: самого имени в файле быть не должно.
    #[must_use]
    pub fn blind_key_log_id(&self, tenant_id: TenantId, label: &[u8]) -> [u8; 32] {
        let mut prf = blake3::Hasher::new_keyed(&self.derive_tenant_blind_index_key(tenant_id));
        prf.update(b"cryptox.blind.key-log.v1:");
        prf.update(label);
        *prf.finalize().as_bytes()
    }
}

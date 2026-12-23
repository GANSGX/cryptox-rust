//! Долговременные секреты самого сервера.

use crate::{EncryptedStorageEngine, StorageError, redb_err, tables::SERVER_SECRETS_TABLE};
use cryptox_proto::TenantId;
use zeroize::Zeroizing;

const TABLE_TAG: &[u8] = b"table:server_secrets_v1:";

/// Назначение секрета, ровно 16 байт.
pub type SecretName = [u8; 16];

fn secret_key(tenant_id: TenantId, name: SecretName) -> [u8; 32] {
    let mut key = [0u8; 32];
    key[..16].copy_from_slice(tenant_id.as_bytes());
    key[16..].copy_from_slice(&name);
    key
}

impl EncryptedStorageEngine {
    pub fn put_server_secret(
        &self,
        tenant_id: TenantId,
        name: SecretName,
        secret: &[u8],
    ) -> Result<(), StorageError> {
        let key = secret_key(tenant_id, name);
        let sealed = self.seal_disk_record(tenant_id, TABLE_TAG, &key, secret)?;
        let txn = self.db.begin_write().map_err(redb_err)?;
        txn.open_table(SERVER_SECRETS_TABLE)
            .map_err(redb_err)?
            .insert(key, sealed.as_slice())
            .map_err(redb_err)?;
        txn.commit().map_err(redb_err)
    }

    pub fn get_server_secret(
        &self,
        tenant_id: TenantId,
        name: SecretName,
    ) -> Result<Option<Zeroizing<Vec<u8>>>, StorageError> {
        let key = secret_key(tenant_id, name);
        let txn = self.db.begin_read().map_err(redb_err)?;
        let table = txn.open_table(SERVER_SECRETS_TABLE).map_err(redb_err)?;
        table
            .get(key)
            .map_err(redb_err)?
            .map(|sealed| {
                self.open_disk_record(tenant_id, TABLE_TAG, &key, sealed.value())
                    .map(Zeroizing::new)
            })
            .transpose()
    }
}

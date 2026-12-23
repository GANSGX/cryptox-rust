//! Долговременные секреты самого сервера.
//!
//! Они заперты дважды: ключом данных и отдельным служебным ключом. Украденной базы вместе
//! с ее ключом не хватит, чтобы подбирать пароли пользователей.

use crate::{EncryptedStorageEngine, StorageError, aead, redb_err, tables::SERVER_SECRETS_TABLE};
use cryptox_proto::TenantId;
use zeroize::Zeroizing;

const TABLE_TAG: &[u8] = b"table:server_secrets_v1:";

/// Назначение секрета, ровно 16 байт.
pub type SecretName = [u8; 16];

/// Ключ, который хранится отдельно от базы и от ее корневого ключа.
pub type ServiceKey = Zeroizing<[u8; 32]>;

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
        service_key: &ServiceKey,
        secret: &[u8],
    ) -> Result<(), StorageError> {
        let key = secret_key(tenant_id, name);
        let inner = aead::seal(service_key, &key, secret)?;
        let sealed = self.seal_disk_record(tenant_id, TABLE_TAG, &key, &inner)?;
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
        service_key: &ServiceKey,
    ) -> Result<Option<Zeroizing<Vec<u8>>>, StorageError> {
        let key = secret_key(tenant_id, name);
        let txn = self.db.begin_read().map_err(redb_err)?;
        let table = txn.open_table(SERVER_SECRETS_TABLE).map_err(redb_err)?;
        table
            .get(key)
            .map_err(redb_err)?
            .map(|sealed| {
                let inner = self.open_disk_record(tenant_id, TABLE_TAG, &key, sealed.value())?;
                aead::open(service_key, &key, &inner)
                    .map(Zeroizing::new)
                    .map_err(|_| StorageError::WrongServiceKey)
            })
            .transpose()
    }
}

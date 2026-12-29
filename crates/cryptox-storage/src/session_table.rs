//! Сессии входа: переживают перезапуск сервера, на диске лежит только хэш токена.

use crate::{EncryptedStorageEngine, StorageError, commit, redb_err, tables::SESSIONS_TABLE};
use cryptox_proto::TenantId;
use prost::Message;
use redb::ReadableTable;

const TABLE_TAG: &[u8] = b"table:sessions_v2:";

#[derive(Clone, PartialEq, Eq, Message)]
pub struct PersistedSession {
    #[prost(string, tag = "1")]
    pub username: String,
    #[prost(uint64, tag = "2")]
    pub created_ms: u64,
    #[prost(uint64, tag = "3")]
    pub last_used_ms: u64,
    /// Например «Chrome 143, Windows 11». Пусто, пока устройство не назвалось.
    #[prost(string, tag = "4")]
    pub device_name: String,
    #[prost(string, tag = "5")]
    pub device_model: String,
    /// Откуда устройство подключалось в последний раз.
    #[prost(string, tag = "6")]
    pub last_address: String,
    /// О входе есть уведомление. Его нет только у входа, с которым создали аккаунт.
    #[prost(bool, tag = "7")]
    pub is_announced: bool,
}

impl EncryptedStorageEngine {
    pub fn put_sessions(
        &self,
        tenant_id: TenantId,
        sessions: &[([u8; 32], PersistedSession)],
    ) -> Result<(), StorageError> {
        if sessions.is_empty() {
            return Ok(());
        }
        let txn = self.db.begin_write().map_err(redb_err)?;
        {
            let mut table = txn.open_table(SESSIONS_TABLE).map_err(redb_err)?;
            for (key, session) in sessions {
                let raw = session.encode_to_vec();
                let sealed = self.seal_disk_record(tenant_id, TABLE_TAG, key, &raw)?;
                table.insert(key, sealed.as_slice()).map_err(redb_err)?;
            }
        }
        commit(txn)
    }

    pub fn delete_sessions(&self, keys: &[[u8; 32]]) -> Result<(), StorageError> {
        if keys.is_empty() {
            return Ok(());
        }
        let txn = self.db.begin_write().map_err(redb_err)?;
        {
            let mut table = txn.open_table(SESSIONS_TABLE).map_err(redb_err)?;
            for key in keys {
                table.remove(key).map_err(redb_err)?;
            }
        }
        commit(txn)
    }

    pub fn load_all_sessions(
        &self,
        tenant_id: TenantId,
    ) -> Result<Vec<([u8; 32], PersistedSession)>, StorageError> {
        let txn = self.db.begin_read().map_err(redb_err)?;
        let table = txn.open_table(SESSIONS_TABLE).map_err(redb_err)?;
        let mut out = Vec::new();
        for item in table.iter().map_err(redb_err)? {
            let (key, sealed) = item.map_err(redb_err)?;
            let key = key.value();
            let raw = self.open_disk_record(tenant_id, TABLE_TAG, &key, sealed.value())?;
            let session = PersistedSession::decode(raw.as_slice())
                .map_err(|_| StorageError::DiskTamperDetected)?;
            out.push((key, session));
        }
        Ok(out)
    }
}

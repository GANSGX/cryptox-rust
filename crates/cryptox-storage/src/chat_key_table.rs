//! Ключи чатов. Сервер хранит их запечатанными для участников и открыть не может.

use crate::{
    EncryptedStorageEngine, StorageError, redb_err, tables::CHAT_KEYS_TABLE, usage_table::row_bytes,
};
use cryptox_proto::{ChannelId, ChatKeyProto, TenantId};
use prost::Message;
use redb::ReadableTable;

const TABLE_TAG: &[u8] = b"table:chat_keys_v1:";

fn chat_key_index(tenant_id: TenantId, channel_id: ChannelId, epoch: u32) -> [u8; 36] {
    let mut key = [0u8; 36];
    key[..16].copy_from_slice(tenant_id.as_bytes());
    key[16..32].copy_from_slice(channel_id.as_bytes());
    key[32..].copy_from_slice(&epoch.to_be_bytes());
    key
}

impl EncryptedStorageEngine {
    fn open_chat_key_record(
        &self,
        tenant_id: TenantId,
        key: &[u8; 36],
        sealed: &[u8],
    ) -> Result<ChatKeyProto, StorageError> {
        let raw = self.open_disk_record(tenant_id, TABLE_TAG, key, sealed)?;
        ChatKeyProto::decode(raw.as_slice()).map_err(|_| StorageError::DiskTamperDetected)
    }

    /// Добавляет следующий ключ чата. Номера идут подряд, занятый не перезаписывается:
    /// если собеседник успел раньше, возвращается его ключ. Место считается за создателем.
    pub fn append_chat_key(&self, record: &ChatKeyProto) -> Result<ChatKeyProto, StorageError> {
        let tenant_id = TenantId::from_slice(&record.tenant_id)?;
        let channel_id = ChannelId::from_slice(&record.channel_id)?;
        let key = chat_key_index(tenant_id, channel_id, record.epoch);
        let previous = record
            .epoch
            .checked_sub(1)
            .ok_or(StorageError::InvalidKey("номер ключа чата"))?;

        let txn = self.db.begin_write().map_err(redb_err)?;
        {
            let mut table = txn.open_table(CHAT_KEYS_TABLE).map_err(redb_err)?;
            if let Some(taken) = table.get(key).map_err(redb_err)? {
                return self.open_chat_key_record(tenant_id, &key, taken.value());
            }
            let has_previous = previous == 0
                || table
                    .get(chat_key_index(tenant_id, channel_id, previous))
                    .map_err(redb_err)?
                    .is_some();
            if !has_previous {
                return Err(StorageError::InvalidKey("пропущен номер ключа чата"));
            }
            let sealed =
                self.seal_disk_record(tenant_id, TABLE_TAG, &key, &record.encode_to_vec())?;
            table.insert(key, sealed.as_slice()).map_err(redb_err)?;
            let added = row_bytes(&key, &sealed);
            self.count_message_bytes(&txn, tenant_id, &record.creator_user_id, 0, added)?;
        }
        txn.commit().map_err(redb_err)?;
        Ok(record.clone())
    }

    pub fn get_chat_key(
        &self,
        tenant_id: TenantId,
        channel_id: ChannelId,
        epoch: u32,
    ) -> Result<Option<ChatKeyProto>, StorageError> {
        let key = chat_key_index(tenant_id, channel_id, epoch);
        let txn = self.db.begin_read().map_err(redb_err)?;
        let table = txn.open_table(CHAT_KEYS_TABLE).map_err(redb_err)?;
        table
            .get(key)
            .map_err(redb_err)?
            .map(|sealed| self.open_chat_key_record(tenant_id, &key, sealed.value()))
            .transpose()
    }

    /// Ключи с номерами больше `after`, по порядку. Второе значение: есть ли еще.
    pub fn fetch_chat_keys(
        &self,
        tenant_id: TenantId,
        channel_id: ChannelId,
        after: u32,
        limit: usize,
    ) -> Result<(Vec<ChatKeyProto>, bool), StorageError> {
        let Some(first) = after.checked_add(1) else {
            return Ok((Vec::new(), false));
        };
        let range = chat_key_index(tenant_id, channel_id, first)
            ..=chat_key_index(tenant_id, channel_id, u32::MAX);
        let txn = self.db.begin_read().map_err(redb_err)?;
        let table = txn.open_table(CHAT_KEYS_TABLE).map_err(redb_err)?;
        let mut found = table.range(range).map_err(redb_err)?;
        let mut keys = Vec::new();
        for item in found.by_ref().take(limit) {
            let (key, sealed) = item.map_err(redb_err)?;
            keys.push(self.open_chat_key_record(tenant_id, &key.value(), sealed.value())?);
        }
        Ok((keys, found.next().is_some()))
    }
}

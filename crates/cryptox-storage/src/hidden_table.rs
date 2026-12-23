//! Сообщения, которые человек удалил только у себя.

use crate::{EncryptedStorageEngine, StorageError, redb_err, tables::HIDDEN_MESSAGES_TABLE};
use cryptox_proto::{ChannelId, MessageId, TenantId, UserId};
use redb::WriteTransaction;
use std::collections::HashSet;

const TABLE_TAG: &[u8] = b"table:hidden_messages_v1:";

fn hidden_key(tenant: TenantId, channel: ChannelId, message: &[u8], user: &[u8]) -> [u8; 64] {
    let mut key = [0u8; 64];
    let parts = [
        tenant.as_bytes().as_slice(),
        channel.as_bytes(),
        message,
        user,
    ];
    for (slot, part) in key.as_chunks_mut::<16>().0.iter_mut().zip(parts) {
        slot.copy_from_slice(part);
    }
    key
}

impl EncryptedStorageEngine {
    pub fn hide_message(
        &self,
        tenant_id: TenantId,
        channel_id: ChannelId,
        message_id: MessageId,
        user_id: UserId,
    ) -> Result<(), StorageError> {
        let key = hidden_key(
            tenant_id,
            channel_id,
            message_id.as_bytes(),
            user_id.as_bytes(),
        );
        let sealed = self.seal_disk_record(tenant_id, TABLE_TAG, &key, &[])?;
        let txn = self.db.begin_write().map_err(redb_err)?;
        txn.open_table(HIDDEN_MESSAGES_TABLE)
            .map_err(redb_err)?
            .insert(key, sealed.as_slice())
            .map_err(redb_err)?;
        txn.commit().map_err(redb_err)
    }

    /// Какие сообщения с номерами от `first` до `last` человек скрыл.
    pub fn hidden_messages(
        &self,
        tenant_id: TenantId,
        channel_id: ChannelId,
        (first, last): (MessageId, MessageId),
        user_id: UserId,
    ) -> Result<HashSet<Vec<u8>>, StorageError> {
        let lower = hidden_key(tenant_id, channel_id, first.as_bytes(), &[0; 16]);
        let upper = hidden_key(tenant_id, channel_id, last.as_bytes(), &[0xFF; 16]);
        let txn = self.db.begin_read().map_err(redb_err)?;
        let table = txn.open_table(HIDDEN_MESSAGES_TABLE).map_err(redb_err)?;
        let mut hidden = HashSet::new();
        for item in table.range(lower..=upper).map_err(redb_err)? {
            let (key, sealed) = item.map_err(redb_err)?;
            let key = key.value();
            if key[48..] == *user_id.as_bytes() {
                self.open_disk_record(tenant_id, TABLE_TAG, &key, sealed.value())?;
                hidden.insert(key[32..48].to_vec());
            }
        }
        Ok(hidden)
    }

    /// Убирает отметки удаленного у всех сообщения.
    pub(crate) fn forget_hidden(
        &self,
        txn: &WriteTransaction,
        tenant_id: TenantId,
        channel_id: ChannelId,
        message_id: MessageId,
    ) -> Result<(), StorageError> {
        let range = hidden_key(tenant_id, channel_id, message_id.as_bytes(), &[0; 16])
            ..=hidden_key(tenant_id, channel_id, message_id.as_bytes(), &[0xFF; 16]);
        txn.open_table(HIDDEN_MESSAGES_TABLE)
            .map_err(redb_err)?
            .retain_in(range, |_, _| false)
            .map_err(redb_err)
    }
}

//! Почтовые ящики устройств: конверты лежат здесь, пока устройство не подтвердит получение.

use crate::{
    DeviceId16, EncryptedStorageEngine, StorageError, key_package_table::device_key, redb_err,
    tables::SEALED_MAILBOX_TABLE,
};
use cryptox_proto::{SealedDeliveryProto, SealedItemProto, TenantId};
use prost::Message;
use redb::ReadableTable;

const TABLE_TAG: &[u8] = b"table:sealed_mailbox_v1:";
/// Под этим номером лежит последний выданный номер: после подтверждения он не должен повториться.
const COUNTER: u64 = 0;
const MAX_WAITING: u64 = 20_000;

fn read_counter(raw: &[u8]) -> Result<u64, StorageError> {
    raw.try_into()
        .map(u64::from_be_bytes)
        .map_err(|_| StorageError::DiskTamperDetected)
}

impl EncryptedStorageEngine {
    /// Раскладывает конверты по ящикам одной транзакцией: либо доставлены все, либо ни один.
    pub fn deliver_sealed(
        &self,
        tenant_id: TenantId,
        sender: &str,
        now_ms: u64,
        deliveries: &[(DeviceId16, &SealedDeliveryProto)],
    ) -> Result<(), StorageError> {
        let txn = self.db.begin_write().map_err(redb_err)?;
        {
            let mut table = txn.open_table(SEALED_MAILBOX_TABLE).map_err(redb_err)?;
            for (device, delivery) in deliveries {
                let owner =
                    self.compute_blind_username_key(tenant_id, &delivery.recipient_username)?;
                let counter_key = device_key(&owner, *device, COUNTER);
                let last = match table.get(counter_key).map_err(redb_err)? {
                    Some(sealed) => read_counter(&self.open_disk_record(
                        tenant_id,
                        TABLE_TAG,
                        &counter_key,
                        sealed.value(),
                    )?)?,
                    None => 0,
                };
                let mailbox =
                    device_key(&owner, *device, 1)..=device_key(&owner, *device, u64::MAX);
                let oldest = table
                    .range(mailbox)
                    .map_err(redb_err)?
                    .next()
                    .transpose()
                    .map_err(redb_err)?
                    .map(|(key, _)| key.value());
                let sequence = last + 1;
                if let Some(oldest) = oldest
                    && device_key(&owner, *device, sequence.saturating_sub(MAX_WAITING)) >= oldest
                {
                    return Err(StorageError::LimitReached("ящик получателя"));
                }
                let item = SealedItemProto {
                    sequence,
                    sender_username: sender.to_string(),
                    timestamp_ms: now_ms,
                    payload: delivery.payload.clone(),
                };
                let records = [
                    (counter_key, sequence.to_be_bytes().to_vec()),
                    (device_key(&owner, *device, sequence), item.encode_to_vec()),
                ];
                for (key, record) in records {
                    let sealed = self.seal_disk_record(tenant_id, TABLE_TAG, &key, &record)?;
                    table.insert(key, sealed.as_slice()).map_err(redb_err)?;
                }
            }
        }
        txn.commit().map_err(redb_err)
    }

    /// Удаляет подтвержденные конверты и отдает следующие. Второе значение: есть ли еще.
    pub fn fetch_sealed(
        &self,
        tenant_id: TenantId,
        username: &str,
        device: DeviceId16,
        acknowledged: u64,
        limit: usize,
    ) -> Result<(Vec<SealedItemProto>, bool), StorageError> {
        let owner = self.compute_blind_username_key(tenant_id, username)?;
        if acknowledged > 0 {
            let txn = self.db.begin_write().map_err(redb_err)?;
            {
                let mut table = txn.open_table(SEALED_MAILBOX_TABLE).map_err(redb_err)?;
                let done = device_key(&owner, device, 1)..=device_key(&owner, device, acknowledged);
                table.retain_in(done, |_, _| false).map_err(redb_err)?;
            }
            txn.commit().map_err(redb_err)?;
        }
        let txn = self.db.begin_read().map_err(redb_err)?;
        let table = txn.open_table(SEALED_MAILBOX_TABLE).map_err(redb_err)?;
        let waiting = device_key(&owner, device, acknowledged.saturating_add(1).max(1))
            ..=device_key(&owner, device, u64::MAX);
        let mut items = Vec::new();
        for item in table.range(waiting).map_err(redb_err)? {
            if items.len() == limit {
                return Ok((items, true));
            }
            let (key, sealed) = item.map_err(redb_err)?;
            let raw = self.open_disk_record(tenant_id, TABLE_TAG, &key.value(), sealed.value())?;
            items.push(
                SealedItemProto::decode(raw.as_slice())
                    .map_err(|_| StorageError::DiskTamperDetected)?,
            );
        }
        Ok((items, false))
    }
}

//! Пакеты ключей устройств для сквозного шифрования.

use crate::{EncryptedStorageEngine, StorageError, redb_err, tables::KEY_PACKAGES_TABLE};
use cryptox_proto::{DeviceKeyPackageProto, TenantId};
use redb::ReadableTable;

pub type DeviceId16 = [u8; 16];

const TABLE_TAG: &[u8] = b"table:key_packages_v1:";
const LAST_RESORT: u64 = 0;
const MAX_ONE_TIME_PER_DEVICE: usize = 100;
const MAX_DEVICES: usize = 16;

/// Ключ записи устройства: слепой хэш имени, устройство, номер.
pub(crate) fn device_key(owner: &[u8; 48], device: DeviceId16, number: u64) -> [u8; 72] {
    let mut key = [0u8; 72];
    key[..48].copy_from_slice(owner);
    key[48..64].copy_from_slice(&device);
    key[64..].copy_from_slice(&number.to_be_bytes());
    key
}

fn device_of(key: &[u8; 72]) -> DeviceId16 {
    let mut device = [0u8; 16];
    device.copy_from_slice(&key[48..64]);
    device
}

fn number_of(key: &[u8; 72]) -> u64 {
    let mut number = [0u8; 8];
    number.copy_from_slice(&key[64..]);
    u64::from_be_bytes(number)
}

/// Все номера пакетов владельца по порядку: устройство за устройством.
fn owner_keys(
    table: &impl ReadableTable<[u8; 72], &'static [u8]>,
    owner: &[u8; 48],
) -> Result<Vec<[u8; 72]>, StorageError> {
    let range = device_key(owner, [0; 16], 0)..=device_key(owner, [0xFF; 16], u64::MAX);
    table
        .range(range)
        .map_err(redb_err)?
        .map(|item| item.map(|(key, _)| key.value()).map_err(redb_err))
        .collect()
}

impl EncryptedStorageEngine {
    /// Добавляет одноразовые пакеты и заменяет запасной, если он передан.
    /// Возвращает число оставшихся одноразовых пакетов.
    pub fn publish_key_packages(
        &self,
        tenant_id: TenantId,
        username: &str,
        device: DeviceId16,
        one_time: &[Vec<u8>],
        last_resort: Option<&[u8]>,
    ) -> Result<usize, StorageError> {
        let owner = self.compute_blind_username_key(tenant_id, username)?;
        let txn = self.db.begin_write().map_err(redb_err)?;
        let left = {
            let mut table = txn.open_table(KEY_PACKAGES_TABLE).map_err(redb_err)?;
            let keys = owner_keys(&table, &owner)?;
            let is_known = keys.iter().any(|key| device_of(key) == device);
            let mut devices: Vec<_> = keys.iter().map(device_of).collect();
            devices.dedup();
            if !is_known && devices.len() >= MAX_DEVICES {
                return Err(StorageError::LimitReached("устройства пользователя"));
            }
            // Без запасного пакета устройство стало бы недоступным, когда одноразовые закончатся
            if !is_known && last_resort.is_none() {
                return Err(StorageError::InvalidKey("нет запасного пакета ключей"));
            }
            let own: Vec<_> = keys
                .iter()
                .filter(|key| device_of(key) == device && number_of(key) != LAST_RESORT)
                .collect();
            let left = own.len() + one_time.len();
            if left > MAX_ONE_TIME_PER_DEVICE {
                return Err(StorageError::LimitReached("пакеты ключей устройства"));
            }
            let next = own.last().map_or(1, |key| number_of(key) + 1);
            let fresh = (next..).zip(one_time.iter().map(Vec::as_slice));
            for (number, package) in last_resort
                .map(|p| (LAST_RESORT, p))
                .into_iter()
                .chain(fresh)
            {
                let key = device_key(&owner, device, number);
                let sealed = self.seal_disk_record(tenant_id, TABLE_TAG, &key, package)?;
                table.insert(key, sealed.as_slice()).map_err(redb_err)?;
            }
            left
        };
        txn.commit().map_err(redb_err)?;
        Ok(left)
    }

    /// Выдает по одному пакету на каждое устройство пользователя. Одноразовый пакет при этом
    /// удаляется, запасной остается.
    pub fn claim_key_packages(
        &self,
        tenant_id: TenantId,
        username: &str,
    ) -> Result<Vec<DeviceKeyPackageProto>, StorageError> {
        let owner = self.compute_blind_username_key(tenant_id, username)?;
        let txn = self.db.begin_write().map_err(redb_err)?;
        let mut claimed = Vec::new();
        {
            let mut table = txn.open_table(KEY_PACKAGES_TABLE).map_err(redb_err)?;
            let keys = owner_keys(&table, &owner)?;
            for own in keys.chunk_by(|a, b| device_of(a) == device_of(b)) {
                let one_time = own.iter().find(|key| number_of(key) != LAST_RESORT);
                let Some(key) = one_time.or_else(|| own.first()) else {
                    continue;
                };
                let sealed = table
                    .get(*key)
                    .map_err(redb_err)?
                    .map(|record| record.value().to_vec())
                    .ok_or(StorageError::DiskTamperDetected)?;
                claimed.push(DeviceKeyPackageProto {
                    device_id: device_of(key).to_vec(),
                    key_package: self.open_disk_record(tenant_id, TABLE_TAG, key, &sealed)?,
                });
                if one_time.is_some() {
                    table.remove(*key).map_err(redb_err)?;
                }
            }
        }
        txn.commit().map_err(redb_err)?;
        Ok(claimed)
    }

    /// Сколько одноразовых пакетов осталось у устройства. `None`: устройство не зарегистрировано.
    pub fn count_key_packages(
        &self,
        tenant_id: TenantId,
        username: &str,
        device: DeviceId16,
    ) -> Result<Option<usize>, StorageError> {
        let owner = self.compute_blind_username_key(tenant_id, username)?;
        let txn = self.db.begin_read().map_err(redb_err)?;
        let table = txn.open_table(KEY_PACKAGES_TABLE).map_err(redb_err)?;
        let range = device_key(&owner, device, LAST_RESORT)..=device_key(&owner, device, u64::MAX);
        let total = table.range(range).map_err(redb_err)?.count();
        // Запасной пакет есть у каждого зарегистрированного устройства
        Ok(total.checked_sub(1))
    }
}

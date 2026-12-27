//! Аккаунты пользователей.

use crate::tables::ACCOUNTS_TABLE;
use crate::{EncryptedStorageEngine, StorageError, commit, redb_err};
use cryptox_proto::{EncryptedVaultBlob, PersistedUserAccountProto, TenantId};
use prost::Message;
use redb::WriteTransaction;
use std::sync::atomic::Ordering;
use zeroize::Zeroizing;

impl EncryptedStorageEngine {
    /// Меняет аккаунт и заводит его личные данные заново: или все, или ничего.
    pub fn renew_user_account(
        &self,
        account: &PersistedUserAccountProto,
        private_data: &EncryptedVaultBlob,
    ) -> Result<(), StorageError> {
        self.write_account(account, |txn| self.reset_private_data(txn, private_data))
    }

    /// Сохраняет новый аккаунт вместе с первой версией его личных данных: или все, или ничего.
    pub fn create_user_account(
        &self,
        account: &PersistedUserAccountProto,
        private_data: &EncryptedVaultBlob,
    ) -> Result<(), StorageError> {
        self.write_account(account, |txn| {
            let saved = self.write_private_data(txn, private_data)?;
            if saved == *private_data {
                Ok(())
            } else {
                Err(StorageError::InvalidKey("личные данные уже есть"))
            }
        })
    }

    /// Меняет запись аккаунта, личные данные остаются прежними.
    pub fn update_user_account(
        &self,
        account: &PersistedUserAccountProto,
    ) -> Result<(), StorageError> {
        self.write_account(account, |_| Ok(()))
    }

    fn write_account(
        &self,
        account: &PersistedUserAccountProto,
        also: impl FnOnce(&WriteTransaction) -> Result<(), StorageError>,
    ) -> Result<(), StorageError> {
        let tenant_id = TenantId::from_slice(&account.tenant_id)?;
        let blind_key = self.compute_blind_username_key(tenant_id, &account.username)?;
        let raw_proto = Zeroizing::new(account.encode_to_vec());
        let sealed =
            self.seal_disk_record(tenant_id, b"table:accounts_v2:", &blind_key, &raw_proto)?;

        let write_txn = self.db.begin_write().map_err(redb_err)?;
        {
            let mut table = write_txn.open_table(ACCOUNTS_TABLE).map_err(redb_err)?;
            table
                .insert(blind_key, sealed.as_slice())
                .map_err(redb_err)?;
        }
        also(&write_txn)?;
        commit(write_txn)?;

        self.group_commits.fetch_add(1, Ordering::Relaxed);
        self.records_written.fetch_add(1, Ordering::Relaxed);
        Ok(())
    }

    pub fn load_all_user_accounts(
        &self,
        tenant_id: TenantId,
    ) -> Result<Vec<PersistedUserAccountProto>, StorageError> {
        let read_txn = self.db.begin_read().map_err(redb_err)?;
        let table = read_txn.open_table(ACCOUNTS_TABLE).map_err(redb_err)?;

        let mut lower_bound = [0u8; 48];
        lower_bound[..16].copy_from_slice(tenant_id.as_bytes());
        let mut upper_bound = [0xFFu8; 48];
        upper_bound[..16].copy_from_slice(tenant_id.as_bytes());

        let mut accounts = Vec::new();
        let range_iter = table.range(lower_bound..=upper_bound).map_err(redb_err)?;

        for item in range_iter {
            let (k_guard, v_guard) = item.map_err(redb_err)?;
            let k_val = k_guard.value();
            let raw =
                self.open_disk_record(tenant_id, b"table:accounts_v2:", &k_val, v_guard.value())?;
            let acc = PersistedUserAccountProto::decode(raw.as_slice())
                .map_err(|_| StorageError::DiskTamperDetected)?;
            accounts.push(acc);
        }
        self.l2_reads
            .fetch_add(accounts.len() as u64, Ordering::Relaxed);
        Ok(accounts)
    }
}

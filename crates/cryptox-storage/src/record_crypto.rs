//! Ключи арендаторов, слепые индексы и шифрование записей на диске.

use crate::{
    EncryptedStorageEngine, StorageError,
    aead::{self, Key},
};
use cryptox_proto::TenantId;
use std::sync::atomic::Ordering;
use zeroize::Zeroizing;

impl EncryptedStorageEngine {
    /// Выводит изолированный 256-битный ключ шифрования диска `StorageTenantKey` для конкретной компании (`TenantId`).
    pub(crate) fn derive_tenant_disk_key(&self, tenant_id: TenantId) -> Key {
        let mut kdf = blake3::Hasher::new_keyed(&self.data_key);
        kdf.update(b"cryptox.storage.at-rest.aead-key.v1:");
        kdf.update(tenant_id.as_bytes());
        Zeroizing::new(*kdf.finalize().as_bytes())
    }

    /// Выводит изолированный 256-битный ключ для построения Слепых Индексов (`Blind Index Key`) компании.
    pub(crate) fn derive_tenant_blind_index_key(&self, tenant_id: TenantId) -> Key {
        let mut kdf = blake3::Hasher::new_keyed(&self.data_key);
        kdf.update(b"cryptox.storage.blind-index-prf.v1:");
        kdf.update(tenant_id.as_bytes());
        Zeroizing::new(*kdf.finalize().as_bytes())
    }

    /// Вычисляет 48-байтный слепой ключ поиска `@username` на диске:
    /// `[16B TenantId || 32B BLAKE3_Keyed(TenantBlindIndexKey, normalized_username)]`.
    pub fn compute_blind_username_key(
        &self,
        tenant_id: TenantId,
        raw_username: &str,
    ) -> Result<[u8; 48], StorageError> {
        let norm = raw_username
            .trim()
            .trim_start_matches('@')
            .to_ascii_lowercase();
        if norm.len() < 3 || norm.len() > 32 {
            return Err(StorageError::InvalidKey("invalid username length"));
        }

        let blind_key = self.derive_tenant_blind_index_key(tenant_id);
        let mut prf = blake3::Hasher::new_keyed(&blind_key);
        prf.update(b"cryptox.blind.username.v1:");
        prf.update(norm.as_bytes());
        let blind_hash = prf.finalize();

        let mut composite = [0u8; 48];
        composite[..16].copy_from_slice(tenant_id.as_bytes());
        composite[16..48].copy_from_slice(blind_hash.as_bytes());
        Ok(composite)
    }

    /// Шифрует запись. Она привязана к своей таблице и ключу: переставить ее незаметно нельзя.
    pub(crate) fn seal_disk_record(
        &self,
        tenant_id: TenantId,
        table_tag: &[u8],
        primary_key_bytes: &[u8],
        plaintext_record: &[u8],
    ) -> Result<Vec<u8>, StorageError> {
        let sealed = aead::seal(
            &self.derive_tenant_disk_key(tenant_id),
            &[table_tag, primary_key_bytes].concat(),
            plaintext_record,
        )?;
        let bytes = (primary_key_bytes.len() + sealed.len()) as u64;
        self.sealed_bytes.fetch_add(bytes, Ordering::Relaxed);
        Ok(sealed)
    }

    pub(crate) fn open_disk_record(
        &self,
        tenant_id: TenantId,
        table_tag: &[u8],
        primary_key_bytes: &[u8],
        sealed_record: &[u8],
    ) -> Result<Vec<u8>, StorageError> {
        aead::open(
            &self.derive_tenant_disk_key(tenant_id),
            &[table_tag, primary_key_bytes].concat(),
            sealed_record,
        )
    }
}

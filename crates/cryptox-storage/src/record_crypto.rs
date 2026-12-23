//! Ключи арендаторов, слепые индексы и шифрование записей на диске (`AES-256-GCM` + `AAD`).

use crate::{EncryptedStorageEngine, StorageError};
use aes_gcm::{
    Aes256Gcm, Nonce as AesNonce,
    aead::{Aead, KeyInit, Payload},
};
use cryptox_proto::TenantId;
use rand_core::{OsRng, RngCore};
use zeroize::Zeroizing;

impl EncryptedStorageEngine {
    /// Выводит изолированный 256-битный ключ шифрования диска `StorageTenantKey` для конкретной компании (`TenantId`).
    pub(crate) fn derive_tenant_disk_key(&self, tenant_id: TenantId) -> Zeroizing<[u8; 32]> {
        let mut kdf = blake3::Hasher::new_keyed(&self.storage_root_key);
        kdf.update(b"cryptox.storage.at-rest.aead-key.v1:");
        kdf.update(tenant_id.as_bytes());
        Zeroizing::new(*kdf.finalize().as_bytes())
    }

    /// Выводит изолированный 256-битный ключ для построения Слепых Индексов (`Blind Index Key`) компании.
    pub(crate) fn derive_tenant_blind_index_key(&self, tenant_id: TenantId) -> Zeroizing<[u8; 32]> {
        let mut kdf = blake3::Hasher::new_keyed(&self.storage_root_key);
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

    /// Запечатывает произвольную запись перед записью на диск (`AES-256-GCM` + `AAD = table_tag || primary_key`).
    /// Формат на диске: `[12 байт Nonce] || [Ciphertext + 16 байт GCM Tag]`.
    pub(crate) fn seal_disk_record(
        &self,
        tenant_id: TenantId,
        table_tag: &[u8],
        primary_key_bytes: &[u8],
        plaintext_record: &[u8],
    ) -> Result<Vec<u8>, StorageError> {
        let disk_key = self.derive_tenant_disk_key(tenant_id);
        let cipher = Aes256Gcm::new((&*disk_key).into());

        let mut nonce_bytes = [0u8; 12];
        OsRng.fill_bytes(&mut nonce_bytes);
        let nonce = AesNonce::from_slice(&nonce_bytes);

        let mut aad = Vec::with_capacity(table_tag.len() + primary_key_bytes.len());
        aad.extend_from_slice(table_tag);
        aad.extend_from_slice(primary_key_bytes);

        let ciphertext = cipher
            .encrypt(
                nonce,
                Payload {
                    msg: plaintext_record,
                    aad: &aad,
                },
            )
            .map_err(|_| StorageError::DiskTamperDetected)?;

        let mut out = Vec::with_capacity(12 + ciphertext.len());
        out.extend_from_slice(&nonce_bytes);
        out.extend_from_slice(&ciphertext);
        Ok(out)
    }

    /// Расшифровывает и проверяет целостность записи с диска (`AES-256-GCM` + `AAD`).
    /// Если в файле БД изменен хотя бы 1 бит или запись переставлена под другой ключ — возвращает `DiskTamperDetected`!
    pub(crate) fn open_disk_record(
        &self,
        tenant_id: TenantId,
        table_tag: &[u8],
        primary_key_bytes: &[u8],
        sealed_record: &[u8],
    ) -> Result<Vec<u8>, StorageError> {
        if sealed_record.len() < 12 + 16 {
            return Err(StorageError::DiskTamperDetected);
        }
        let disk_key = self.derive_tenant_disk_key(tenant_id);
        let cipher = Aes256Gcm::new((&*disk_key).into());

        let nonce = AesNonce::from_slice(&sealed_record[..12]);
        let ciphertext = &sealed_record[12..];

        let mut aad = Vec::with_capacity(table_tag.len() + primary_key_bytes.len());
        aad.extend_from_slice(table_tag);
        aad.extend_from_slice(primary_key_bytes);

        cipher
            .decrypt(
                nonce,
                Payload {
                    msg: ciphertext,
                    aad: &aad,
                },
            )
            .map_err(|_| StorageError::DiskTamperDetected)
    }
}

//! Шифрование фрагментов медиа ключом чата.

use super::ChatSession;
use crate::{error::CryptoError, provider::CryptoProvider};
use zeroize::Zeroizing;

impl ChatSession {
    /// Выводит одноразовый 256-битный ключ E2EE для конкретного аудио-чанка (`media_id`, `chunk_index`)
    /// из общего `X25519` секрета `master_channel_seed` Алисы и Боба.
    fn derive_media_chunk_key(&self, media_id: [u8; 16], chunk_index: u32) -> Zeroizing<[u8; 32]> {
        let mut hasher = blake3::Hasher::new_keyed(&self.master_channel_seed);
        hasher.update(b"cryptox.voice-chunk-key.v1:");
        hasher.update(self.tenant_id.as_bytes());
        hasher.update(self.channel_id.as_bytes());
        hasher.update(&media_id);
        hasher.update(&chunk_index.to_be_bytes());
        Zeroizing::new(*hasher.finalize().as_bytes())
    }

    #[must_use]
    fn build_media_chunk_aad(&self, media_id: [u8; 16], chunk_index: u32) -> [u8; 76] {
        let mut aad = [0u8; 76];
        aad[..24].copy_from_slice(b"cryptox.voice-chunk.aad:");
        aad[24..40].copy_from_slice(self.tenant_id.as_bytes());
        aad[40..56].copy_from_slice(self.channel_id.as_bytes());
        aad[56..72].copy_from_slice(&media_id);
        aad[72..76].copy_from_slice(&chunk_index.to_be_bytes());
        aad
    }

    /// Сквозное E2EE-шифрование чанка голосового сообщения (`XChaCha20-Poly1305` + `AAD` номера чанка и канала).
    /// Формат буфера: `[1 байт nonce_len] || [nonce] || [ciphertext + 16 байт Poly1305 Tag]`.
    pub fn encrypt_media_chunk(
        &self,
        provider: &dyn CryptoProvider,
        media_id: [u8; 16],
        chunk_index: u32,
        raw_chunk: &[u8],
    ) -> Result<Vec<u8>, CryptoError> {
        let chunk_key = self.derive_media_chunk_key(media_id, chunk_index);
        let nonce = provider.generate_nonce();
        let aad = self.build_media_chunk_aad(media_id, chunk_index);
        let ciphertext = provider.seal(&chunk_key, &nonce, &aad, raw_chunk)?;

        let mut out = Vec::with_capacity(1 + nonce.len() + ciphertext.len());
        out.push(nonce.len() as u8);
        out.extend_from_slice(&nonce);
        out.extend_from_slice(&ciphertext);
        Ok(out)
    }

    /// Расшифровывает и проверяет целостность E2EE аудио-чанка (`XChaCha20-Poly1305` + `AAD`).
    /// Попытка переставить местами два чанка или подставить чанк из чужого чата мгновенно блокируется тегом `Poly1305`.
    pub fn decrypt_media_chunk(
        &self,
        provider: &dyn CryptoProvider,
        media_id: [u8; 16],
        chunk_index: u32,
        sealed_chunk: &[u8],
    ) -> Result<Vec<u8>, CryptoError> {
        if sealed_chunk.len() < 2 {
            return Err(CryptoError::AeadIntegrityFailure);
        }
        let nonce_len = usize::from(sealed_chunk[0]);
        if sealed_chunk.len() <= 1 + nonce_len + 16 {
            return Err(CryptoError::AeadIntegrityFailure);
        }
        let nonce = &sealed_chunk[1..=nonce_len];
        let ciphertext = &sealed_chunk[1 + nonce_len..];
        let chunk_key = self.derive_media_chunk_key(media_id, chunk_index);
        let aad = self.build_media_chunk_aad(media_id, chunk_index);
        provider.open(&chunk_key, nonce, &aad, ciphertext)
    }
}

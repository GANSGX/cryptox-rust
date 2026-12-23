//! Шифр записей: `XChaCha20-Poly1305`.
//!
//! Случайный 192-битный nonce не повторится ни при каком числе записей. У `AES-256-GCM` он
//! 96-битный, и один ключ безопасен только для 2^32 записей (NIST SP 800-38D).

use crate::StorageError;
use chacha20poly1305::{
    KeyInit, XChaCha20Poly1305, XNonce,
    aead::{Aead, Payload},
};
use rand_core::{OsRng, RngCore};
use zeroize::Zeroizing;

const NONCE_LEN: usize = 24;

pub(crate) type Key = Zeroizing<[u8; 32]>;

/// Формат: `nonce || шифртекст с меткой подлинности`.
pub(crate) fn seal(key: &Key, aad: &[u8], plaintext: &[u8]) -> Result<Vec<u8>, StorageError> {
    let mut nonce = [0u8; NONCE_LEN];
    OsRng.fill_bytes(&mut nonce);
    let payload = Payload {
        msg: plaintext,
        aad,
    };
    let ciphertext = XChaCha20Poly1305::new((&**key).into())
        .encrypt(XNonce::from_slice(&nonce), payload)
        .map_err(|_| StorageError::Encryption)?;
    let mut out = Vec::with_capacity(NONCE_LEN + ciphertext.len());
    out.extend_from_slice(&nonce);
    out.extend_from_slice(&ciphertext);
    Ok(out)
}

/// Расшифровывает и проверяет, что запись не изменена и лежит на своем месте.
pub(crate) fn open(key: &Key, aad: &[u8], sealed: &[u8]) -> Result<Vec<u8>, StorageError> {
    let (nonce, ciphertext) = sealed
        .split_at_checked(NONCE_LEN)
        .ok_or(StorageError::DiskTamperDetected)?;
    let payload = Payload {
        msg: ciphertext,
        aad,
    };
    XChaCha20Poly1305::new((&**key).into())
        .decrypt(XNonce::from_slice(nonce), payload)
        .map_err(|_| StorageError::DiskTamperDetected)
}

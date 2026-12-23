//! Общие операции: случайность, вывод ключей и шифр с проверкой подлинности.

use crate::E2eeError;
use chacha20poly1305::{
    KeyInit, XChaCha20Poly1305, XNonce,
    aead::{Aead, Payload},
};
use cryptox_proto::NONCE_LEN;
use rand_core::{OsRng, RngCore};
use zeroize::Zeroizing;

pub(crate) type Secret = Zeroizing<[u8; 32]>;

pub(crate) fn random<const N: usize>() -> [u8; N] {
    let mut out = [0u8; N];
    OsRng.fill_bytes(&mut out);
    out
}

/// Отдельный ключ для каждого назначения. `context`: постоянная строка назначения.
pub(crate) fn derive(context: &str, secret: &[u8]) -> Secret {
    Zeroizing::new(blake3::derive_key(context, secret))
}

pub(crate) fn seal(
    key: &Secret,
    aad: &[u8],
    plaintext: &[u8],
) -> Result<([u8; NONCE_LEN], Vec<u8>), E2eeError> {
    let nonce = random::<NONCE_LEN>();
    let payload = Payload {
        msg: plaintext,
        aad,
    };
    XChaCha20Poly1305::new(key.as_slice().into())
        .encrypt(XNonce::from_slice(&nonce), payload)
        .map(|ciphertext| (nonce, ciphertext))
        .map_err(|_| E2eeError::Internal)
}

pub(crate) fn open(
    key: &Secret,
    nonce: &[u8],
    aad: &[u8],
    ciphertext: &[u8],
) -> Result<Zeroizing<Vec<u8>>, E2eeError> {
    if nonce.len() != NONCE_LEN {
        return Err(E2eeError::Undecryptable);
    }
    let payload = Payload {
        msg: ciphertext,
        aad,
    };
    XChaCha20Poly1305::new(key.as_slice().into())
        .decrypt(XNonce::from_slice(nonce), payload)
        .map(Zeroizing::new)
        .map_err(|_| E2eeError::Undecryptable)
}

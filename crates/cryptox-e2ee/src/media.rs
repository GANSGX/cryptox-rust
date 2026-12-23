//! Шифрование файлов и голосовых по частям. У каждого файла свой ключ, он передается
//! внутри зашифрованного сообщения.

use crate::{
    E2eeError,
    primitives::{Secret, open, random, seal},
};
use cryptox_proto::NONCE_LEN;
use zeroize::Zeroizing;

pub const MEDIA_KEY_LEN: usize = 32;

#[must_use]
pub fn new_media_key() -> [u8; MEDIA_KEY_LEN] {
    random()
}

fn file_key(raw: &[u8]) -> Result<Secret, E2eeError> {
    raw.try_into()
        .map(Zeroizing::new)
        .map_err(|_| E2eeError::InvalidInput("ключ файла"))
}

/// Часть привязана к файлу и своему месту: переставить или подменить ее нельзя.
/// Недостающие части видны по их числу в самом сообщении.
fn chunk_aad(media_id: &[u8; 16], index: u32) -> Vec<u8> {
    let mut aad = b"cryptox.media.v1".to_vec();
    aad.extend_from_slice(media_id);
    aad.extend_from_slice(&index.to_be_bytes());
    aad
}

pub fn seal_media_chunk(
    key: &[u8],
    media_id: &[u8; 16],
    index: u32,
    data: &[u8],
) -> Result<Vec<u8>, E2eeError> {
    let (nonce, ciphertext) = seal(&file_key(key)?, &chunk_aad(media_id, index), data)?;
    Ok([nonce.as_slice(), &ciphertext].concat())
}

pub fn open_media_chunk(
    key: &[u8],
    media_id: &[u8; 16],
    index: u32,
    sealed: &[u8],
) -> Result<Vec<u8>, E2eeError> {
    let (nonce, ciphertext) = sealed
        .split_at_checked(NONCE_LEN)
        .ok_or(E2eeError::Undecryptable)?;
    open(
        &file_key(key)?,
        nonce,
        &chunk_aad(media_id, index),
        ciphertext,
    )
    .map(|plain| plain.to_vec())
}

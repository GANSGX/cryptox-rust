//! `cryptox-e2ee` для браузера. Логики здесь нет, только перевод типов.
//! Структуры протокола передаются байтами `Protobuf`.

mod auth;
mod chat;

use cryptox_e2ee::{AccountKeys, E2eeError};
use cryptox_proto::{EncryptedVaultBlob, PublicKeyBundle};
use prost::Message;
use wasm_bindgen::prelude::wasm_bindgen;

fn text(err: E2eeError) -> String {
    err.to_string()
}

fn input(what: &'static str) -> impl Fn() -> String {
    move || text(E2eeError::InvalidInput(what))
}

fn public_keys(raw: &[u8]) -> Result<PublicKeyBundle, String> {
    PublicKeyBundle::from_wire_bytes(raw).map_err(|e| e.to_string())
}

fn vault(raw: &[u8]) -> Result<EncryptedVaultBlob, String> {
    EncryptedVaultBlob::from_wire_bytes(raw).map_err(|e| e.to_string())
}

/// Время приходит из JavaScript числом с плавающей точкой.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn millis(now_ms: f64) -> u64 {
    now_ms.max(0.0) as u64
}

/// Открытый аккаунт: закрытые ключи остаются в памяти модуля.
#[wasm_bindgen]
pub struct Account(AccountKeys);

#[wasm_bindgen]
impl Account {
    /// Открывает аккаунт секретом, сохраненным на этом устройстве.
    pub fn restore(master_secret: &[u8], public: &[u8]) -> Result<Account, String> {
        AccountKeys::restore(master_secret, &public_keys(public)?)
            .map(Self)
            .map_err(text)
    }

    #[must_use]
    pub fn master_secret(&self) -> Vec<u8> {
        self.0.master_secret().to_vec()
    }

    #[must_use]
    pub fn public_keys(&self) -> Vec<u8> {
        self.0.public().encode_to_vec()
    }

    pub fn seal_private_data(&self, version: u32, data: &[u8]) -> Result<Vec<u8>, String> {
        cryptox_e2ee::seal_private_data(&self.0, version.into(), data)
            .map(|blob| blob.encode_to_vec())
            .map_err(text)
    }

    pub fn open_private_data(&self, blob: &[u8]) -> Result<PrivateData, String> {
        let blob = vault(blob)?;
        let data = cryptox_e2ee::open_private_data(&self.0, &blob).map_err(text)?;
        Ok(PrivateData {
            version: u32::try_from(blob.vault_version).map_err(|_| input("версия")())?,
            data: data.to_vec(),
        })
    }
}

#[wasm_bindgen(getter_with_clone)]
pub struct PrivateData {
    pub version: u32,
    pub data: Vec<u8>,
}

#[wasm_bindgen]
#[must_use]
pub fn new_media_key() -> Vec<u8> {
    cryptox_e2ee::new_media_key().to_vec()
}

fn media_id(raw: &[u8]) -> Result<&[u8; 16], String> {
    raw.try_into().map_err(|_| input("номер файла")())
}

#[wasm_bindgen]
pub fn seal_media_chunk(
    key: &[u8],
    media: &[u8],
    index: u32,
    data: &[u8],
) -> Result<Vec<u8>, String> {
    cryptox_e2ee::seal_media_chunk(key, media_id(media)?, index, data).map_err(text)
}

#[wasm_bindgen]
pub fn open_media_chunk(
    key: &[u8],
    media: &[u8],
    index: u32,
    sealed: &[u8],
) -> Result<Vec<u8>, String> {
    cryptox_e2ee::open_media_chunk(key, media_id(media)?, index, sealed).map_err(text)
}

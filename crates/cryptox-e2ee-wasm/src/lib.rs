//! `cryptox-e2ee` для браузера. Логики здесь нет, только перевод типов.
//! Структуры протокола передаются байтами `Protobuf`.

mod auth;
mod chat;
mod key_log;
#[cfg(test)]
mod tests;

use cryptox_e2ee::{AccountKeys, E2eeError, KeyChain};
use cryptox_proto::{EncryptedVaultBlob, PreviousMastersProto, PublicKeyChainProto};
use prost::Message;
use wasm_bindgen::prelude::wasm_bindgen;

fn text(err: E2eeError) -> String {
    err.to_string()
}

fn input(what: &'static str) -> impl Fn() -> String {
    move || text(E2eeError::InvalidInput(what))
}

/// Проверяет, что ключи подписаны владельцем и каждые следующие передал прежний.
fn key_chain(raw: &[u8]) -> Result<KeyChain, String> {
    let chain = PublicKeyChainProto::from_wire_bytes(raw).map_err(|e| e.to_string())?;
    KeyChain::verify(&chain).map_err(text)
}

fn previous_masters(raw: &[u8]) -> Result<Vec<EncryptedVaultBlob>, String> {
    PreviousMastersProto::decode(raw)
        .map(|saved| saved.vaults)
        .map_err(|e| e.to_string())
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
    pub fn restore(
        master_secret: &[u8],
        public_keys: &[u8],
        previous: &[u8],
    ) -> Result<Account, String> {
        let chain = key_chain(public_keys)?;
        AccountKeys::restore(master_secret, &chain, &previous_masters(previous)?)
            .map(Self)
            .map_err(text)
    }

    /// Тот же аккаунт с новыми ключами взамен украденных.
    pub fn rotate(&self) -> Result<Account, String> {
        self.0.rotate().map(Self).map_err(text)
    }

    #[must_use]
    pub fn username(&self) -> String {
        self.0.public().username.clone()
    }

    #[must_use]
    pub fn master_secret(&self) -> Vec<u8> {
        self.0.master_secret().to_vec()
    }

    /// Действующие ключи: их принимает сервер.
    #[must_use]
    pub fn public_keys(&self) -> Vec<u8> {
        self.0.public().encode_to_vec()
    }

    /// Ключи всех версий: их хранит устройство.
    #[must_use]
    pub fn key_chain(&self) -> Vec<u8> {
        self.0.chain().to_proto().encode_to_vec()
    }

    #[must_use]
    pub fn previous_masters(&self) -> Vec<u8> {
        let vaults = self.0.previous_masters().to_vec();
        PreviousMastersProto { vaults }.encode_to_vec()
    }

    /// Последний прежний секрет, запертый новым.
    #[must_use]
    pub fn last_previous_master(&self) -> Option<Vec<u8>> {
        self.0.previous_masters().last().map(Message::encode_to_vec)
    }

    /// Номер первых личных данных при действующих ключах. Помещается в `u32`: ключи меняются
    /// не больше тысячи раз.
    #[must_use]
    pub fn first_private_version(&self) -> u32 {
        let version = cryptox_e2ee::first_private_version(self.0.public().key_version);
        u32::try_from(version).unwrap_or(u32::MAX)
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

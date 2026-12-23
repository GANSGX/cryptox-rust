//! Личный чат: ключи собеседника, ключи чата и сообщения.

use crate::{Account, input, millis, public_keys, text};
use cryptox_e2ee::{
    ChatKey, NewMessage, create_chat_key, open_chat_key, open_message, safety_code, seal_message,
    verify_public_keys,
};
use cryptox_proto::{ChatKeyProto, EncryptedEnvelope, PublicKeyBundle};
use prost::Message;
use std::collections::BTreeMap;
use wasm_bindgen::prelude::wasm_bindgen;

#[wasm_bindgen]
pub struct SecureChat {
    peer: PublicKeyBundle,
    keys: BTreeMap<u32, ChatKey>,
    /// Последний номер ключа на сервере, даже если сам ключ открыть не удалось.
    latest_epoch: u32,
}

/// Открытые сведения о сообщении: их видит и сервер.
#[wasm_bindgen(getter_with_clone)]
pub struct EnvelopeInfo {
    pub message_id: Vec<u8>,
    pub sender_user_id: Vec<u8>,
    pub key_epoch: u32,
    pub revision: u32,
}

fn envelope(raw: &[u8]) -> Result<EncryptedEnvelope, String> {
    EncryptedEnvelope::from_wire_bytes(raw).map_err(|e| e.to_string())
}

#[wasm_bindgen]
pub fn describe_envelope(raw: &[u8]) -> Result<EnvelopeInfo, String> {
    let envelope = envelope(raw)?;
    Ok(EnvelopeInfo {
        message_id: envelope.message_id,
        sender_user_id: envelope.sender_user_id,
        key_epoch: envelope.key_epoch,
        revision: envelope.revision,
    })
}

#[wasm_bindgen]
impl SecureChat {
    /// Проверяет, что ключи собеседника подписаны им самим.
    #[wasm_bindgen(constructor)]
    pub fn new(peer: &[u8]) -> Result<SecureChat, String> {
        let peer = public_keys(peer)?;
        verify_public_keys(&peer).map_err(text)?;
        Ok(Self {
            peer,
            keys: BTreeMap::new(),
            latest_epoch: 0,
        })
    }

    #[must_use]
    pub fn peer_username(&self) -> String {
        self.peer.username.clone()
    }

    #[must_use]
    pub fn peer_user_id(&self) -> Vec<u8> {
        self.peer.user_id.clone()
    }

    #[must_use]
    pub fn peer_fingerprint(&self) -> Vec<u8> {
        self.peer.fingerprint().to_vec()
    }

    #[must_use]
    pub fn safety_code(&self, account: &Account) -> String {
        safety_code(account.0.public(), &self.peer)
    }

    #[must_use]
    pub fn has_key(&self, epoch: u32) -> bool {
        self.keys.contains_key(&epoch)
    }

    /// Проверяет и открывает ключ чата, полученный с сервера.
    pub fn add_key(&mut self, account: &Account, record: &[u8]) -> Result<(), String> {
        let record = ChatKeyProto::from_wire_bytes(record).map_err(|e| e.to_string())?;
        self.latest_epoch = self.latest_epoch.max(record.epoch);
        if !self.keys.contains_key(&record.epoch) {
            let key = open_chat_key(&account.0, &self.peer, &record).map_err(text)?;
            self.keys.insert(record.epoch, key);
        }
        Ok(())
    }

    #[wasm_bindgen(getter)]
    #[must_use]
    pub fn latest_epoch(&self) -> u32 {
        self.latest_epoch
    }

    /// Возраст действующего ключа. Бесконечность, если его нет или его не удалось открыть.
    #[must_use]
    #[allow(clippy::cast_precision_loss)]
    pub fn key_age_ms(&self, now_ms: f64) -> f64 {
        self.keys
            .get(&self.latest_epoch)
            .map_or(f64::INFINITY, |key| now_ms - key.created_at_ms() as f64)
    }

    /// Готовит следующий ключ. Он начнет действовать, когда его примет сервер.
    pub fn next_key(&self, account: &Account, now_ms: f64) -> Result<Vec<u8>, String> {
        let epoch = self.latest_epoch.saturating_add(1);
        create_chat_key(&account.0, &self.peer, epoch, millis(now_ms))
            .map(|(record, _)| record.encode_to_vec())
            .map_err(text)
    }

    /// `media_ids`: номера вложений подряд, по 16 байт. `replaces`: прежний конверт при правке.
    pub fn seal(
        &self,
        account: &Account,
        payload: &[u8],
        media_ids: &[u8],
        replaces: Option<Vec<u8>>,
        now_ms: f64,
    ) -> Result<Vec<u8>, String> {
        let key = self
            .keys
            .get(&self.latest_epoch)
            .ok_or_else(input("нет ключа чата"))?;
        let (ids, rest) = media_ids.as_chunks::<16>();
        if !rest.is_empty() {
            return Err(input("номер файла")());
        }
        let message = NewMessage {
            payload,
            media_ids: ids.iter().map(|id| id.to_vec()).collect(),
        };
        let old = replaces.as_deref().map(envelope).transpose()?;
        seal_message(&account.0, key, message, old.as_ref(), millis(now_ms))
            .map(|sealed| sealed.encode_to_vec())
            .map_err(text)
    }

    /// Проверяет подпись и расшифровывает сообщение.
    pub fn open(&self, account: &Account, raw: &[u8]) -> Result<Vec<u8>, String> {
        let envelope = envelope(raw)?;
        let key = self
            .keys
            .get(&envelope.key_epoch)
            .ok_or_else(input("нет ключа чата"))?;
        open_message(&account.0, &self.peer, key, &envelope).map_err(text)
    }
}

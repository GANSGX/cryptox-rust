//! Личный чат: ключи собеседника, ключи чата и сообщения.

use crate::{Account, input, key_chain, millis, text};
use cryptox_e2ee::{
    ChatKeyRing, KeyChain, NewMessage, create_chat_key, disproves_peer, open_message, seal_message,
};
use cryptox_proto::{ChatKeyProto, EncryptedEnvelope};
use prost::Message;
use wasm_bindgen::prelude::wasm_bindgen;

#[wasm_bindgen]
pub struct SecureChat {
    peer: KeyChain,
    keys: ChatKeyRing,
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
        Ok(Self {
            peer: key_chain(peer)?,
            keys: ChatKeyRing::default(),
        })
    }

    #[must_use]
    pub fn peer_username(&self) -> String {
        self.peer.current().username.clone()
    }

    #[must_use]
    pub fn peer_user_id(&self) -> Vec<u8> {
        self.peer.current().user_id.clone()
    }

    /// Собеседник сменил ключи. Прежние обязаны остаться в новой цепочке.
    pub fn update_peer(&mut self, peer: &[u8]) -> Result<(), String> {
        let peer = key_chain(peer)?;
        if peer.find(&self.peer.current().fingerprint()).is_none() {
            return Err(input("чужая цепочка ключей")());
        }
        self.peer = peer;
        Ok(())
    }

    #[must_use]
    pub fn has_key(&self, epoch: u32) -> bool {
        self.keys.get(epoch).is_some()
    }

    /// Проверяет и открывает ключ чата, полученный с сервера.
    pub fn add_key(&mut self, account: &Account, record: &[u8]) -> Result<(), String> {
        let record = ChatKeyProto::from_wire_bytes(record).map_err(|e| e.to_string())?;
        self.keys.add(&account.0, &self.peer, &record).map_err(text)
    }

    /// Доказывает ли ключ чата с сервера, что собеседник подменен.
    #[must_use]
    pub fn disproves_peer(&self, account: &Account, record: &[u8]) -> bool {
        ChatKeyProto::from_wire_bytes(record)
            .is_ok_and(|record| disproves_peer(&account.0, &self.peer, &record))
    }

    /// Возраст действующего ключа. Бесконечность, если писать нечем: ключа нет, его не удалось
    /// открыть или у кого-то из участников сменились ключи.
    #[must_use]
    #[allow(clippy::cast_precision_loss)]
    pub fn key_age_ms(&self, account: &Account, now_ms: f64) -> f64 {
        self.keys
            .active(&account.0, &self.peer)
            .map_or(f64::INFINITY, |key| now_ms - key.created_at_ms() as f64)
    }

    /// Готовит следующий ключ. Он начнет действовать, когда его примет сервер.
    pub fn next_key(&self, account: &Account, now_ms: f64) -> Result<Vec<u8>, String> {
        let epoch = self.keys.latest_epoch().saturating_add(1);
        create_chat_key(&account.0, self.peer.current(), epoch, millis(now_ms))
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
            .active(&account.0, &self.peer)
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
    pub fn open(&self, raw: &[u8]) -> Result<Vec<u8>, String> {
        let envelope = envelope(raw)?;
        let key = self
            .keys
            .get(envelope.key_epoch)
            .ok_or_else(input("нет ключа чата"))?;
        open_message(key, &envelope).map_err(text)
    }
}

/// Отпечатки ключей собеседника: по ним приложение узнает его в следующий раз.
#[wasm_bindgen]
pub struct PeerIdentity(KeyChain);

#[wasm_bindgen]
impl PeerIdentity {
    #[wasm_bindgen(constructor)]
    pub fn new(peer: &[u8]) -> Result<PeerIdentity, String> {
        key_chain(peer).map(Self)
    }

    #[must_use]
    pub fn username(&self) -> String {
        self.0.current().username.clone()
    }

    #[must_use]
    pub fn fingerprint(&self) -> Vec<u8> {
        self.0.current().fingerprint().to_vec()
    }

    /// Номер версии ключей. Помещается в `u32`: цепочка не длиннее тысячи.
    #[must_use]
    pub fn version(&self) -> u32 {
        u32::try_from(self.0.current().key_version).unwrap_or(u32::MAX)
    }

    /// Числились ли эти ключи за человеком раньше или сейчас.
    #[must_use]
    pub fn knows(&self, fingerprint: &[u8]) -> bool {
        self.0.find(fingerprint).is_some()
    }
}

//! Открытые ключи аккаунта и ключи чатов.

use crate::{MAX_ENVELOPE_WIRE_BYTES, ProtoError};
use prost::Message;
use serde::{Deserialize, Serialize};

/// Длина открытого ключа X-Wing (X25519 + ML-KEM-768).
pub const SEALING_KEY_LEN: usize = 1216;

/// Дописывает поле вместе с его длиной: разные наборы полей не могут дать одинаковые байты.
pub fn push_field(buf: &mut Vec<u8>, field: &[u8]) {
    buf.extend_from_slice(&(field.len() as u64).to_be_bytes());
    buf.extend_from_slice(field);
}

/// Открытые ключи аккаунта. Подписаны самим аккаунтом, поэтому сервер не может
/// переставить их другому пользователю.
#[derive(Clone, PartialEq, Eq, Message, Serialize, Deserialize)]
pub struct PublicKeyBundle {
    #[prost(bytes = "vec", tag = "1")]
    pub tenant_id: Vec<u8>,
    #[prost(bytes = "vec", tag = "2")]
    pub user_id: Vec<u8>,
    #[prost(string, tag = "3")]
    pub username: String,
    /// Проверяет подписи сообщений (Ed25519).
    #[prost(bytes = "vec", tag = "4")]
    pub ed25519_verifying_key: Vec<u8>,
    /// На этот ключ запечатываются ключи чатов (X-Wing).
    #[prost(bytes = "vec", tag = "5")]
    pub sealing_public_key: Vec<u8>,
    #[prost(uint64, tag = "6")]
    pub key_version: u64,
    #[prost(bytes = "vec", tag = "7")]
    pub self_signature: Vec<u8>,
    /// Подпись предыдущими ключами: замену подтверждает сам владелец. У первых ключей пусто.
    #[prost(bytes = "vec", tag = "8")]
    pub handover_signature: Vec<u8>,
}

/// Все ключи аккаунта по порядку версий. Последние действуют, прежними проверяется история.
#[derive(Clone, PartialEq, Eq, Message)]
pub struct PublicKeyChainProto {
    #[prost(message, repeated, tag = "1")]
    pub versions: Vec<PublicKeyBundle>,
}

impl PublicKeyChainProto {
    pub fn from_wire_bytes(bytes: &[u8]) -> Result<Self, ProtoError> {
        decode_limited(bytes)
    }
}

impl PublicKeyBundle {
    #[must_use]
    pub fn canonical_signing_bytes(&self) -> Vec<u8> {
        let mut buf = b"cryptox.account-keys.v1".to_vec();
        for field in [
            self.tenant_id.as_slice(),
            &self.user_id,
            self.username.as_bytes(),
            &self.ed25519_verifying_key,
            &self.sealing_public_key,
            &self.key_version.to_be_bytes(),
        ] {
            push_field(&mut buf, field);
        }
        buf
    }

    /// Это подписывают прежние ключи, когда передают аккаунт новым.
    #[must_use]
    pub fn canonical_handover_bytes(&self) -> Vec<u8> {
        let mut buf = b"cryptox.account-keys.handover.v1".to_vec();
        push_field(&mut buf, &self.canonical_signing_bytes());
        buf
    }

    /// Отпечаток ключей: меняется при подмене любого из них.
    #[must_use]
    pub fn fingerprint(&self) -> [u8; 32] {
        *blake3::hash(&self.canonical_signing_bytes()).as_bytes()
    }

    pub fn from_wire_bytes(bytes: &[u8]) -> Result<Self, ProtoError> {
        decode_limited(bytes)
    }
}

/// Ключ чата, запечатанный для одного участника.
#[derive(Clone, PartialEq, Eq, Message)]
pub struct ChatKeyMemberProto {
    #[prost(bytes = "vec", tag = "1")]
    pub user_id: Vec<u8>,
    /// Отпечаток ключей участника, которые видел создатель.
    #[prost(bytes = "vec", tag = "2")]
    pub fingerprint: Vec<u8>,
    #[prost(bytes = "vec", tag = "3")]
    pub encapsulated_key: Vec<u8>,
    #[prost(bytes = "vec", tag = "4")]
    pub sealed_key: Vec<u8>,
}

/// Ключ чата номер `epoch`. Сервер хранит его, но открыть не может.
#[derive(Clone, PartialEq, Eq, Message)]
pub struct ChatKeyProto {
    #[prost(bytes = "vec", tag = "1")]
    pub tenant_id: Vec<u8>,
    #[prost(bytes = "vec", tag = "2")]
    pub channel_id: Vec<u8>,
    /// Номера идут подряд с единицы.
    #[prost(uint32, tag = "3")]
    pub epoch: u32,
    #[prost(uint64, tag = "4")]
    pub created_at_ms: u64,
    #[prost(bytes = "vec", tag = "5")]
    pub creator_user_id: Vec<u8>,
    /// По возрастанию `user_id`.
    #[prost(message, repeated, tag = "6")]
    pub members: Vec<ChatKeyMemberProto>,
    /// Подпись создателя над `canonical_signing_bytes`.
    #[prost(bytes = "vec", tag = "7")]
    pub signature: Vec<u8>,
}

impl ChatKeyProto {
    /// К этим данным привязан каждый запечатанный ключ: переставить его в другой чат нельзя.
    #[must_use]
    pub fn canonical_context(&self) -> Vec<u8> {
        let mut buf = b"cryptox.chat-key.v1".to_vec();
        for field in [
            self.tenant_id.as_slice(),
            &self.channel_id,
            &self.epoch.to_be_bytes(),
            &self.created_at_ms.to_be_bytes(),
            &self.creator_user_id,
        ] {
            push_field(&mut buf, field);
        }
        for member in &self.members {
            push_field(&mut buf, &member.user_id);
            push_field(&mut buf, &member.fingerprint);
        }
        buf
    }

    #[must_use]
    pub fn canonical_signing_bytes(&self) -> Vec<u8> {
        let mut buf = self.canonical_context();
        for member in &self.members {
            push_field(&mut buf, &member.encapsulated_key);
            push_field(&mut buf, &member.sealed_key);
        }
        buf
    }

    pub fn from_wire_bytes(bytes: &[u8]) -> Result<Self, ProtoError> {
        decode_limited(bytes)
    }
}

pub(crate) fn decode_limited<M: Message + Default>(bytes: &[u8]) -> Result<M, ProtoError> {
    if bytes.len() > MAX_ENVELOPE_WIRE_BYTES {
        return Err(ProtoError::PayloadTooLarge {
            size: bytes.len(),
            max: MAX_ENVELOPE_WIRE_BYTES,
        });
    }
    M::decode(bytes).map_err(|e| ProtoError::DecodeError(e.to_string()))
}

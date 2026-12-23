//! Сейф ключей аккаунта, внутренний токен сервисов и регистрация.

use crate::{ProtoError, PublicKeyBundle, keys::decode_limited};
use prost::Message;
use serde::{Deserialize, Serialize};

/// Данные, которые открывает только владелец аккаунта: сервер хранит их как есть.
#[derive(Clone, PartialEq, Eq, Message, Serialize, Deserialize)]
pub struct EncryptedVaultBlob {
    #[prost(bytes = "vec", tag = "1")]
    pub tenant_id: Vec<u8>,
    #[prost(bytes = "vec", tag = "2")]
    pub user_id: Vec<u8>,
    #[prost(uint64, tag = "3")]
    pub vault_version: u64,
    #[prost(bytes = "vec", tag = "4")]
    pub nonce: Vec<u8>,
    #[prost(bytes = "vec", tag = "5")]
    pub encrypted_payload: Vec<u8>,
}

impl EncryptedVaultBlob {
    #[must_use]
    pub fn to_wire_bytes(&self) -> Vec<u8> {
        self.encode_to_vec()
    }

    pub fn from_wire_bytes(bytes: &[u8]) -> Result<Self, ProtoError> {
        decode_limited(bytes)
    }
}

/// Бинарный криптографический сессионный токен (`SignedSessionToken`, модель PASETO v4 Public / Ed25519).
///
/// Выпускается сервисом `auth-vault-svc` и проверяется шлюзом `edge-gateway` автономно в памяти
/// по публичному ключу `Ed25519` без единого сетевого запроса к БД или сервису авторизации (Bulkhead Pattern).
#[derive(Clone, PartialEq, Eq, Message, Serialize, Deserialize)]
pub struct SignedSessionToken {
    #[prost(bytes = "vec", tag = "1")]
    pub token_id: Vec<u8>,
    #[prost(bytes = "vec", tag = "2")]
    pub tenant_id: Vec<u8>,
    #[prost(bytes = "vec", tag = "3")]
    pub user_id: Vec<u8>,
    #[prost(bytes = "vec", tag = "4")]
    pub device_id: Vec<u8>,
    #[prost(uint64, tag = "5")]
    pub issued_at_ms: u64,
    #[prost(uint64, tag = "6")]
    pub expires_at_ms: u64,
    /// Цифровая подпись `Ed25519` (64 байта) сервиса `auth-vault-svc`.
    #[prost(bytes = "vec", tag = "7")]
    pub ed25519_signature: Vec<u8>,
}

impl SignedSessionToken {
    /// Канонический байтовый буфер для подписи и верификации токена.
    #[must_use]
    pub fn canonical_signing_bytes(&self) -> Vec<u8> {
        let mut buf = Vec::with_capacity(112);
        buf.extend_from_slice(b"cryptox.session-token.v1:");
        buf.extend_from_slice(&self.token_id);
        buf.extend_from_slice(&self.tenant_id);
        buf.extend_from_slice(&self.user_id);
        buf.extend_from_slice(&self.device_id);
        buf.extend_from_slice(&self.issued_at_ms.to_le_bytes());
        buf.extend_from_slice(&self.expires_at_ms.to_le_bytes());
        buf
    }

    #[must_use]
    pub fn to_wire_bytes(&self) -> Vec<u8> {
        self.encode_to_vec()
    }

    pub fn from_wire_bytes(bytes: &[u8]) -> Result<Self, ProtoError> {
        if bytes.len() > 2048 {
            return Err(ProtoError::PayloadTooLarge {
                size: bytes.len(),
                max: 2048,
            });
        }
        Self::decode(bytes).map_err(|e| ProtoError::DecodeError(e.to_string()))
    }
}

/// Новый аккаунт. Пароля и ключа восстановления здесь нет: сервер получает только записи
/// `OPAQUE`, по которым их нельзя прочитать, и сейфы, которые не может открыть.
#[derive(Clone, PartialEq, Eq, Message, Serialize, Deserialize)]
pub struct RegisterUserRequest {
    #[prost(message, optional, tag = "1")]
    pub public_key_bundle: Option<PublicKeyBundle>,
    #[prost(bytes = "vec", tag = "2")]
    pub password_record: Vec<u8>,
    #[prost(bytes = "vec", tag = "3")]
    pub recovery_record: Vec<u8>,
}

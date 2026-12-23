//! Облачный сейф, токены и вход.

use crate::{DeviceId, MAX_ENVELOPE_WIRE_BYTES, ProtoError, PublicKeyBundle};
use prost::Message;
use serde::{Deserialize, Serialize};

/// Зашифрованный Облачный Сейф Ключей (`EncryptedVaultBlob`).
///
/// Хранится в облаке (`auth-vault-svc`) для мгновенной синхронизации всей истории чатов
/// при входе сотрудника с нового ноутбука или телефона (как в Яндекс.Мессенджере / Telegram),
/// но зашифрован ключом, выведенным через `Argon2id` на клиенте. Сервер открыть его не может.
#[derive(Clone, PartialEq, Eq, Message, Serialize, Deserialize)]
pub struct EncryptedVaultBlob {
    #[prost(bytes = "vec", tag = "1")]
    pub tenant_id: Vec<u8>,
    #[prost(bytes = "vec", tag = "2")]
    pub user_id: Vec<u8>,
    #[prost(uint64, tag = "3")]
    pub vault_version: u64,
    #[prost(bytes = "vec", tag = "4")]
    pub argon2_salt: Vec<u8>,
    #[prost(uint32, tag = "5")]
    pub argon2_m_cost_kib: u32,
    #[prost(uint32, tag = "6")]
    pub argon2_t_cost: u32,
    #[prost(uint32, tag = "7")]
    pub argon2_p_cost: u32,
    #[prost(bytes = "vec", tag = "8")]
    pub nonce: Vec<u8>,
    #[prost(bytes = "vec", tag = "9")]
    pub encrypted_payload: Vec<u8>,
}

impl EncryptedVaultBlob {
    /// Канонический AAD облачного сейфа (привязывает шифротекст сейфа к `tenant_id`, `user_id` и `vault_version`).
    #[must_use]
    pub fn canonical_aad(&self) -> Vec<u8> {
        let mut aad = Vec::with_capacity(64);
        aad.extend_from_slice(b"cryptox.cloud-vault.aad.v1:");
        aad.extend_from_slice(&self.tenant_id);
        aad.extend_from_slice(&self.user_id);
        aad.extend_from_slice(&self.vault_version.to_le_bytes());
        aad.extend_from_slice(&self.argon2_m_cost_kib.to_le_bytes());
        aad.extend_from_slice(&self.argon2_t_cost.to_le_bytes());
        aad.extend_from_slice(&self.argon2_p_cost.to_le_bytes());
        aad
    }

    #[must_use]
    pub fn to_wire_bytes(&self) -> Vec<u8> {
        self.encode_to_vec()
    }

    pub fn from_wire_bytes(bytes: &[u8]) -> Result<Self, ProtoError> {
        if bytes.len() > MAX_ENVELOPE_WIRE_BYTES {
            return Err(ProtoError::PayloadTooLarge {
                size: bytes.len(),
                max: MAX_ENVELOPE_WIRE_BYTES,
            });
        }
        Self::decode(bytes).map_err(|e| ProtoError::DecodeError(e.to_string()))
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

/// Запрос Zero-Knowledge регистрации сотрудника в `auth-vault-svc`.
///
/// Сервер получает ТОЛЬКО публичный ключ аутентификации `auth_verifying_key` (Ed25519),
/// самоподписанный `PublicKeyBundle` и зашифрованный `EncryptedVaultBlob`.
/// Пароль и ключ расшифровки сейфа никогда не покидают клиент!
#[derive(Clone, PartialEq, Eq, Message, Serialize, Deserialize)]
pub struct RegisterUserRequest {
    #[prost(bytes = "vec", tag = "1")]
    pub tenant_id: Vec<u8>,
    #[prost(bytes = "vec", tag = "2")]
    pub user_id: Vec<u8>,
    #[prost(string, tag = "3")]
    pub username: String,
    /// Публичный ключ Ed25519 (32 байта), выведенный клиентом из пароля через Argon2id + BLAKE3 domain separation.
    #[prost(bytes = "vec", tag = "4")]
    pub auth_verifying_key: Vec<u8>,
    #[prost(message, optional, tag = "5")]
    pub public_key_bundle: Option<PublicKeyBundle>,
    #[prost(message, optional, tag = "6")]
    pub initial_vault_blob: Option<EncryptedVaultBlob>,
}

/// Одноразовый криптографический вызов (Challenge) от сервера при входе с нового устройства.
#[derive(Clone, PartialEq, Eq, Message, Serialize, Deserialize)]
pub struct LoginChallengeResponse {
    #[prost(bytes = "vec", tag = "1")]
    pub challenge_id: Vec<u8>,
    #[prost(bytes = "vec", tag = "2")]
    pub tenant_id: Vec<u8>,
    #[prost(bytes = "vec", tag = "3")]
    pub user_id: Vec<u8>,
    #[prost(bytes = "vec", tag = "4")]
    pub argon2_salt: Vec<u8>,
    #[prost(uint32, tag = "5")]
    pub argon2_m_cost_kib: u32,
    #[prost(uint32, tag = "6")]
    pub argon2_t_cost: u32,
    #[prost(uint32, tag = "7")]
    pub argon2_p_cost: u32,
    /// Случайные 32 байта (`OsRng`) одноразового челленджа.
    #[prost(bytes = "vec", tag = "8")]
    pub challenge_nonce: Vec<u8>,
    #[prost(uint64, tag = "9")]
    pub expires_at_ms: u64,
}

impl LoginChallengeResponse {
    /// Канонические байты, которые клиент подписывает своим `AuthSigningKey` при входе на устройстве `device_id`.
    #[must_use]
    pub fn canonical_challenge_transcript(&self, device_id: DeviceId) -> Vec<u8> {
        let mut buf = Vec::with_capacity(144);
        buf.extend_from_slice(b"cryptox.auth-challenge.v1:");
        buf.extend_from_slice(&self.challenge_id);
        buf.extend_from_slice(&self.tenant_id);
        buf.extend_from_slice(&self.user_id);
        buf.extend_from_slice(device_id.as_bytes());
        buf.extend_from_slice(&self.challenge_nonce);
        buf.extend_from_slice(&self.expires_at_ms.to_le_bytes());
        buf
    }
}

/// Ответ клиента на одноразовый челлендж входа (Zero-Knowledge Proof of Password).
#[derive(Clone, PartialEq, Eq, Message, Serialize, Deserialize)]
pub struct LoginVerifyRequest {
    #[prost(bytes = "vec", tag = "1")]
    pub challenge_id: Vec<u8>,
    #[prost(bytes = "vec", tag = "2")]
    pub tenant_id: Vec<u8>,
    #[prost(bytes = "vec", tag = "3")]
    pub user_id: Vec<u8>,
    #[prost(bytes = "vec", tag = "4")]
    pub device_id: Vec<u8>,
    /// Подпись Ed25519 (64 байта) над `canonical_challenge_transcript`.
    #[prost(bytes = "vec", tag = "5")]
    pub challenge_signature: Vec<u8>,
}

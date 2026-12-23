//! Зашифрованный конверт сообщения и публичные ключи.

use crate::{
    ChannelId, DeviceId, MAX_ENVELOPE_WIRE_BYTES, MAX_ESCROW_SEALED_KEY_BYTES, MessageId,
    PROTOCOL_VERSION_V1, ProtoError, TenantId, UserId,
};
use prost::Message;
use serde::{Deserialize, Serialize};

/// Поддерживаемые криптонаборы (Crypto-Agility по стандартам CNSA 2.0 и ПП РФ № 313).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, prost::Enumeration)]
#[repr(i32)]
pub enum CipherSuiteId {
    /// Базовый высокоскоростной стек: X25519 + XChaCha20-Poly1305 (256 бит) + BLAKE3 + Ed25519.
    X25519XChaCha20Poly1305Blake3 = 1,
    /// Стек аппаратного ускорения AES-NI: X25519 + AES-256-GCM + SHA-512 + Ed25519.
    X25519Aes256GcmSha512 = 2,
    /// Слот для подключения внешнего сертифицированного СКЗИ заказчика (ГОСТ Р 34.12-2018 «Кузнечик»).
    GostR3412KuznyechikExternalSkzi = 3,
}

impl CipherSuiteId {
    pub fn try_from_proto(value: i32) -> Result<Self, ProtoError> {
        match value {
            1 => Ok(Self::X25519XChaCha20Poly1305Blake3),
            2 => Ok(Self::X25519Aes256GcmSha512),
            3 => Ok(Self::GostR3412KuznyechikExternalSkzi),
            other => Err(ProtoError::UnsupportedCipherSuite(other)),
        }
    }
}

/// Политика шифрования чата в корпорации (`RU_ENTERPRISE_COMPLIANCE_AND_DLP.md`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, prost::Enumeration)]
#[repr(i32)]
pub enum EncryptionPolicy {
    /// Абсолютный Zero-Knowledge («Совет Директоров» / VIP): ключи только у участников чата.
    StrictZeroKnowledge = 1,
    /// Стандартный корпоративный чат: БД мессенджера слепая для админов/хакеров,
    /// но ключ дублируется на аппаратный HSM-ключ Службы Безопасности (DLP) компании.
    CorporateEscrowDlp = 2,
}

/// Публичный пакет ключей пользователя (`KeyPackage`), выдаваемый сервисом `user-directory-svc`
/// при поиске коллеги по `@username`.
#[derive(Clone, PartialEq, Eq, Message, Serialize, Deserialize)]
pub struct PublicKeyBundle {
    #[prost(bytes = "vec", tag = "1")]
    pub tenant_id: Vec<u8>,
    #[prost(bytes = "vec", tag = "2")]
    pub user_id: Vec<u8>,
    #[prost(bytes = "vec", tag = "3")]
    pub device_id: Vec<u8>,
    #[prost(int32, tag = "4")]
    pub cipher_suite: i32,
    /// Публичный ключ цифровой подписи Ed25519 (32 байта).
    #[prost(bytes = "vec", tag = "5")]
    pub ed25519_verifying_key: Vec<u8>,
    /// Публичный ключ согласования Диффи-Хеллмана X25519 (32 байта).
    #[prost(bytes = "vec", tag = "6")]
    pub x25519_public_key: Vec<u8>,
    /// Монотонно растущая версия ключа для дерева Key Transparency (защита от MITM).
    #[prost(uint64, tag = "7")]
    pub key_version: u64,
    /// Самоподпись Ed25519 (64 байта) над всеми полями пакета: гарантирует, что сервер
    /// не может подменить `x25519_public_key` без владения приватным ключом `Ed25519`.
    #[prost(bytes = "vec", tag = "8")]
    pub self_signature: Vec<u8>,
}

impl PublicKeyBundle {
    /// Формирует канонический байтовый массив для проверки цифровой подписи `self_signature`.
    #[must_use]
    pub fn canonical_signing_bytes(&self) -> Vec<u8> {
        let mut buf = Vec::with_capacity(140);
        buf.extend_from_slice(b"cryptox.keybundle.v1:");
        buf.extend_from_slice(&self.tenant_id);
        buf.extend_from_slice(&self.user_id);
        buf.extend_from_slice(&self.device_id);
        buf.extend_from_slice(&self.cipher_suite.to_le_bytes());
        buf.extend_from_slice(&self.ed25519_verifying_key);
        buf.extend_from_slice(&self.x25519_public_key);
        buf.extend_from_slice(&self.key_version.to_le_bytes());
        buf
    }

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

/// Слепой зашифрованный конверт сообщения (`EncryptedEnvelope`, IETF RFC 9750).
///
/// Сервер доставки (`edge-gateway` + `messaging-svc`) маршрутизирует и сохраняет этот конверт
/// в БД по `tenant_id`, `channel_id` и `message_id` (UUIDv7), не имея возможности прочитать `ciphertext`.
#[derive(Clone, PartialEq, Eq, Message, Serialize, Deserialize)]
pub struct EncryptedEnvelope {
    #[prost(uint32, tag = "1")]
    pub protocol_version: u32,
    #[prost(int32, tag = "2")]
    pub cipher_suite: i32,
    #[prost(bytes = "vec", tag = "3")]
    pub tenant_id: Vec<u8>,
    #[prost(bytes = "vec", tag = "4")]
    pub channel_id: Vec<u8>,
    /// Клиентский `UUIDv7`: гарантирует идемпотентность (защиту от дублей при плохом интернете)
    /// и мгновенную курсорную пагинацию в БД.
    #[prost(bytes = "vec", tag = "5")]
    pub message_id: Vec<u8>,
    #[prost(bytes = "vec", tag = "6")]
    pub sender_user_id: Vec<u8>,
    #[prost(bytes = "vec", tag = "7")]
    pub sender_device_id: Vec<u8>,
    /// Номер шага Ratchet-цепочки (Forward Secrecy: каждое сообщение шифруется новым одноразовым ключом).
    #[prost(uint64, tag = "8")]
    pub ratchet_step: u64,
    /// Уникальный Nonce (24 байта для XChaCha20-Poly1305 или 12 байт для AES-256-GCM).
    #[prost(bytes = "vec", tag = "9")]
    pub nonce: Vec<u8>,
    /// Шифротекст сообщения + 16-байтный тег аутентификации Poly1305 / GCM.
    #[prost(bytes = "vec", tag = "10")]
    pub ciphertext: Vec<u8>,
    /// Опциональный запечатанный ключ для аппаратного HSM Службы Безопасности (DLP) компании.
    /// В режиме `StrictZeroKnowledge` поле пустое (`Vec::new()`).
    #[prost(bytes = "vec", tag = "11")]
    pub corporate_escrow_sealed_key: Vec<u8>,
    /// Цифровая подпись отправителя `Ed25519` (64 байта) над заголовком и шифротекстом.
    #[prost(bytes = "vec", tag = "12")]
    pub ed25519_signature: Vec<u8>,
}

impl EncryptedEnvelope {
    /// Вычисляет канонический вектор AAD (Associated Authenticated Data), который подается
    /// внутрь AEAD-шифра (`XChaCha20-Poly1305` / `AES-256-GCM`).
    ///
    /// Если взломанный сервер или хакер попытается изменить хотя бы 1 бит в `tenant_id`,
    /// `channel_id`, `message_id`, `sender_user_id`, `ratchet_step` или `corporate_escrow_sealed_key`,
    /// математическая проверка Poly1305/GCM мгновенно отвергнет пакет!
    #[must_use]
    pub fn canonical_aad(&self) -> Vec<u8> {
        let mut aad = Vec::with_capacity(128 + self.corporate_escrow_sealed_key.len());
        aad.extend_from_slice(b"cryptox.envelope.aad.v1:");
        aad.extend_from_slice(&self.protocol_version.to_le_bytes());
        aad.extend_from_slice(&self.cipher_suite.to_le_bytes());
        aad.extend_from_slice(&self.tenant_id);
        aad.extend_from_slice(&self.channel_id);
        aad.extend_from_slice(&self.message_id);
        aad.extend_from_slice(&self.sender_user_id);
        aad.extend_from_slice(&self.sender_device_id);
        aad.extend_from_slice(&self.ratchet_step.to_le_bytes());
        aad.extend_from_slice(&(self.corporate_escrow_sealed_key.len() as u32).to_le_bytes());
        aad.extend_from_slice(&self.corporate_escrow_sealed_key);
        aad
    }

    /// Байты для цифровой подписи `Ed25519` (включают весь `canonical_aad` + `nonce` + `ciphertext`).
    #[must_use]
    pub fn canonical_signing_bytes(&self) -> Vec<u8> {
        let mut buf = self.canonical_aad();
        buf.extend_from_slice(&self.nonce);
        buf.extend_from_slice(&self.ciphertext);
        buf
    }

    /// Проверяет структурную корректность идентификаторов конверта (Fast validation на `edge-gateway`).
    pub fn validate_structure(&self) -> Result<(), ProtoError> {
        if self.protocol_version != PROTOCOL_VERSION_V1 {
            return Err(ProtoError::InvalidEnvelopeMetadata(
                "unsupported protocol_version",
            ));
        }
        let suite = CipherSuiteId::try_from_proto(self.cipher_suite)?;
        let expected_nonce_len = match suite {
            CipherSuiteId::X25519XChaCha20Poly1305Blake3 => 24,
            CipherSuiteId::X25519Aes256GcmSha512
            | CipherSuiteId::GostR3412KuznyechikExternalSkzi => 12,
        };
        if self.nonce.len() != expected_nonce_len {
            return Err(ProtoError::InvalidEnvelopeMetadata(
                "invalid nonce length for cipher suite",
            ));
        }
        if self.ratchet_step == 0 {
            return Err(ProtoError::InvalidEnvelopeMetadata(
                "ratchet_step must be >= 1",
            ));
        }
        if self.corporate_escrow_sealed_key.len() > MAX_ESCROW_SEALED_KEY_BYTES {
            return Err(ProtoError::InvalidEnvelopeMetadata(
                "corporate_escrow_sealed_key exceeds max bound",
            ));
        }
        let _ = TenantId::from_slice(&self.tenant_id)?;
        let _ = ChannelId::from_slice(&self.channel_id)?;
        let _ = MessageId::from_slice(&self.message_id)?;
        let _ = UserId::from_slice(&self.sender_user_id)?;
        let _ = DeviceId::from_slice(&self.sender_device_id)?;
        if self.ciphertext.len() <= 16 {
            return Err(ProtoError::InvalidEnvelopeMetadata(
                "ciphertext shorter than AEAD tag",
            ));
        }
        if self.ed25519_signature.len() != 64 {
            return Err(ProtoError::InvalidEnvelopeMetadata(
                "invalid ed25519 signature length",
            ));
        }
        Ok(())
    }

    /// Кодирует конверт в бинарный буфер Protobuf для отправки по WebSocket / QUIC / gRPC.
    #[must_use]
    pub fn to_wire_bytes(&self) -> Vec<u8> {
        self.encode_to_vec()
    }

    /// Декодирует конверт из бинарного буфера с защитой от превышения лимита размера.
    pub fn from_wire_bytes(bytes: &[u8]) -> Result<Self, ProtoError> {
        if bytes.len() > MAX_ENVELOPE_WIRE_BYTES {
            return Err(ProtoError::PayloadTooLarge {
                size: bytes.len(),
                max: MAX_ENVELOPE_WIRE_BYTES,
            });
        }
        let env = Self::decode(bytes).map_err(|e| ProtoError::DecodeError(e.to_string()))?;
        env.validate_structure()?;
        Ok(env)
    }
}

//! Зашифрованный конверт сообщения.

use crate::{
    ChannelId, MAX_MEDIA_PER_MESSAGE, MessageId, PROTOCOL_VERSION_V1, ProtoError, TenantId, UserId,
    keys::decode_limited,
};
use prost::Message;
use serde::{Deserialize, Serialize};

pub const NONCE_LEN: usize = 24;
const AEAD_TAG_LEN: usize = 16;
const SIGNATURE_LEN: usize = 64;

/// Сообщение в том виде, в котором его видит сервер. Текст, имя файла и ключи вложений
/// находятся в `ciphertext` (`XChaCha20-Poly1305`), открыть его могут только участники чата.
#[derive(Clone, PartialEq, Eq, Message, Serialize, Deserialize)]
pub struct EncryptedEnvelope {
    #[prost(uint32, tag = "1")]
    pub protocol_version: u32,
    #[prost(bytes = "vec", tag = "2")]
    pub tenant_id: Vec<u8>,
    #[prost(bytes = "vec", tag = "3")]
    pub channel_id: Vec<u8>,
    /// `UUIDv7`: задает порядок и время сообщения.
    #[prost(bytes = "vec", tag = "4")]
    pub message_id: Vec<u8>,
    #[prost(bytes = "vec", tag = "5")]
    pub sender_user_id: Vec<u8>,
    /// Номер ключа чата.
    #[prost(uint32, tag = "6")]
    pub key_epoch: u32,
    /// Номер правки, у нового сообщения ноль.
    #[prost(uint32, tag = "7")]
    pub revision: u32,
    /// Вложения: сервер удаляет их вместе с сообщением и выдает только участникам чата.
    #[prost(bytes = "vec", repeated, tag = "8")]
    pub media_ids: Vec<Vec<u8>>,
    #[prost(bytes = "vec", tag = "9")]
    pub nonce: Vec<u8>,
    #[prost(bytes = "vec", tag = "10")]
    pub ciphertext: Vec<u8>,
    /// Подпись отправителя над `canonical_signing_bytes`.
    #[prost(bytes = "vec", tag = "11")]
    pub ed25519_signature: Vec<u8>,
}

impl EncryptedEnvelope {
    /// Открытые поля, к которым привязан шифр: изменить их незаметно нельзя.
    /// Все идентификаторы проверены на длину в `validate_structure`.
    #[must_use]
    pub fn canonical_aad(&self) -> Vec<u8> {
        let mut aad = b"cryptox.envelope.v1".to_vec();
        aad.extend_from_slice(&self.protocol_version.to_be_bytes());
        aad.extend_from_slice(&self.tenant_id);
        aad.extend_from_slice(&self.channel_id);
        aad.extend_from_slice(&self.message_id);
        aad.extend_from_slice(&self.sender_user_id);
        aad.extend_from_slice(&self.key_epoch.to_be_bytes());
        aad.extend_from_slice(&self.revision.to_be_bytes());
        aad.extend_from_slice(&(self.media_ids.len() as u32).to_be_bytes());
        for id in &self.media_ids {
            aad.extend_from_slice(id);
        }
        aad
    }

    #[must_use]
    pub fn canonical_signing_bytes(&self) -> Vec<u8> {
        let mut buf = self.canonical_aad();
        buf.extend_from_slice(&self.nonce);
        buf.extend_from_slice(&self.ciphertext);
        buf
    }

    /// Проверяет длины и диапазоны. Подпись и шифр здесь не проверяются.
    pub fn validate_structure(&self) -> Result<(), ProtoError> {
        let bad = |what| Err(ProtoError::InvalidEnvelopeMetadata(what));
        if self.protocol_version != PROTOCOL_VERSION_V1 {
            return bad("unsupported protocol_version");
        }
        let _ = TenantId::from_slice(&self.tenant_id)?;
        let _ = ChannelId::from_slice(&self.channel_id)?;
        let _ = MessageId::from_slice(&self.message_id)?;
        let _ = UserId::from_slice(&self.sender_user_id)?;
        if self.key_epoch == 0 {
            return bad("key_epoch must be >= 1");
        }
        if self.media_ids.len() > MAX_MEDIA_PER_MESSAGE
            || self.media_ids.iter().any(|id| id.len() != 16)
        {
            return bad("invalid media ids");
        }
        if self.nonce.len() != NONCE_LEN {
            return bad("invalid nonce length");
        }
        if self.ciphertext.len() <= AEAD_TAG_LEN {
            return bad("ciphertext shorter than AEAD tag");
        }
        if self.ed25519_signature.len() != SIGNATURE_LEN {
            return bad("invalid ed25519 signature length");
        }
        Ok(())
    }

    #[must_use]
    pub fn to_wire_bytes(&self) -> Vec<u8> {
        self.encode_to_vec()
    }

    pub fn from_wire_bytes(bytes: &[u8]) -> Result<Self, ProtoError> {
        let env: Self = decode_limited(bytes)?;
        env.validate_structure()?;
        Ok(env)
    }
}

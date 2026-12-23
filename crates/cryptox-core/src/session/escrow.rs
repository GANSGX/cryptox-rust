//! Корпоративный режим: копия ключа сообщения для службы безопасности.

use super::ChatSession;
use crate::{error::CryptoError, identity::TenantComplianceKeyPair, provider::CryptoProvider};
use cryptox_proto::{ChannelId, EncryptedEnvelope, MessageId, TenantId};
use rand_core::OsRng;
use x25519_dalek::{PublicKey as X25519PublicKey, StaticSecret as X25519StaticSecret};
use zeroize::Zeroizing;

impl ChatSession {
    /// Запечатывает одноразовый ключ сообщения на публичный аппаратный ключ комплаенса/DLP компании.
    pub(super) fn seal_escrow_key(
        provider: &dyn CryptoProvider,
        tenant_id: TenantId,
        channel_id: ChannelId,
        message_id: MessageId,
        compliance_pub: &X25519PublicKey,
        message_key: &[u8; 32],
    ) -> Result<Vec<u8>, CryptoError> {
        let ephemeral_secret = X25519StaticSecret::random_from_rng(OsRng);
        let ephemeral_pub = X25519PublicKey::from(&ephemeral_secret);
        let shared = Zeroizing::new(ephemeral_secret.diffie_hellman(compliance_pub).to_bytes());

        let mut kdf = blake3::Hasher::new_derive_key("cryptox.corporate-escrow-wrap.v1");
        kdf.update(tenant_id.as_bytes());
        kdf.update(channel_id.as_bytes());
        kdf.update(message_id.as_bytes());
        kdf.update(&*shared);
        let wrap_key = Zeroizing::new(*kdf.finalize().as_bytes());

        let nonce = provider.generate_nonce();
        let mut escrow_aad = Vec::with_capacity(48);
        escrow_aad.extend_from_slice(tenant_id.as_bytes());
        escrow_aad.extend_from_slice(channel_id.as_bytes());
        escrow_aad.extend_from_slice(message_id.as_bytes());

        let sealed = provider.seal(&wrap_key, &nonce, &escrow_aad, message_key)?;

        // Формат: [32 байта ephemeral_pub] || [1 байт nonce_len] || [nonce] || [sealed_key]
        let mut out = Vec::with_capacity(33 + nonce.len() + sealed.len());
        out.extend_from_slice(ephemeral_pub.as_bytes());
        out.push(nonce.len() as u8);
        out.extend_from_slice(&nonce);
        out.extend_from_slice(&sealed);
        Ok(out)
    }

    /// Позволяет аппаратному HSM-шлюзу Службы Безопасности (DLP) компании расшифровать сообщение
    /// в режиме `CorporateEscrowDlp`. В режиме `StrictZeroKnowledge` (VIP) возвращает `Err(EscrowNotPresent)`.
    pub fn decrypt_with_corporate_hsm(
        compliance_hsm: &TenantComplianceKeyPair,
        provider: &dyn CryptoProvider,
        envelope: &EncryptedEnvelope,
    ) -> Result<Zeroizing<Vec<u8>>, CryptoError> {
        envelope.validate_structure()?;
        let env_tenant = TenantId::from_slice(&envelope.tenant_id)?;
        if env_tenant != compliance_hsm.tenant_id() {
            return Err(CryptoError::TenantMismatch);
        }
        if envelope.corporate_escrow_sealed_key.len() < 34 {
            return Err(CryptoError::EscrowNotPresent);
        }

        let eph_bytes: [u8; 32] = envelope.corporate_escrow_sealed_key[..32]
            .try_into()
            .map_err(|_| CryptoError::InvalidKeyMaterial("invalid escrow ephemeral key"))?;
        let ephemeral_pub = X25519PublicKey::from(eph_bytes);
        let nonce_len = envelope.corporate_escrow_sealed_key[32] as usize;
        if envelope.corporate_escrow_sealed_key.len() < 33 + nonce_len {
            return Err(CryptoError::AeadIntegrityFailure);
        }

        let nonce = &envelope.corporate_escrow_sealed_key[33..33 + nonce_len];
        let sealed_key = &envelope.corporate_escrow_sealed_key[33 + nonce_len..];

        let channel_id = ChannelId::from_slice(&envelope.channel_id)?;
        let message_id = MessageId::from_slice(&envelope.message_id)?;
        let shared = compliance_hsm.diffie_hellman(&ephemeral_pub);

        let mut kdf = blake3::Hasher::new_derive_key("cryptox.corporate-escrow-wrap.v1");
        kdf.update(env_tenant.as_bytes());
        kdf.update(channel_id.as_bytes());
        kdf.update(message_id.as_bytes());
        kdf.update(&*shared);
        let wrap_key = Zeroizing::new(*kdf.finalize().as_bytes());

        let mut escrow_aad = Vec::with_capacity(48);
        escrow_aad.extend_from_slice(env_tenant.as_bytes());
        escrow_aad.extend_from_slice(channel_id.as_bytes());
        escrow_aad.extend_from_slice(message_id.as_bytes());

        let raw_msg_key =
            Zeroizing::new(provider.open(&wrap_key, nonce, &escrow_aad, sealed_key)?);
        let msg_key: [u8; 32] = raw_msg_key
            .as_slice()
            .try_into()
            .map_err(|_| CryptoError::AeadIntegrityFailure)?;

        let aad = envelope.canonical_aad();
        let plaintext = provider.open(&msg_key, &envelope.nonce, &aad, &envelope.ciphertext)?;
        Ok(Zeroizing::new(plaintext))
    }
}

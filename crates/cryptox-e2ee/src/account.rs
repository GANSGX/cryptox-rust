//! Ключи аккаунта.

use crate::{
    E2eeError,
    primitives::{Secret, derive, random},
};
use cryptox_proto::{PublicKeyBundle, SEALING_KEY_LEN, TenantId, UserId};
use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};
use hpke::{Kem as _, Serializable as _, kem::XWing};
use zeroize::Zeroizing;

pub(crate) type SealingPrivate = <XWing as hpke::Kem>::PrivateKey;

const FIRST_KEY_VERSION: u64 = 1;

/// Закрытые ключи аккаунта. Живут только на устройстве владельца.
pub struct AccountKeys {
    master: Secret,
    signing: SigningKey,
    pub(crate) sealing: SealingPrivate,
    public: PublicKeyBundle,
}

impl AccountKeys {
    /// Новый аккаунт. `now_ms` входит в идентификатор пользователя.
    #[must_use]
    pub fn generate(tenant_id: TenantId, username: &str, now_ms: u64) -> Self {
        let user_id = UserId::from_parts(now_ms, random());
        Self::from_master(random(), tenant_id, user_id, username)
    }

    pub(crate) fn from_master(
        master: [u8; 32],
        tenant_id: TenantId,
        user_id: UserId,
        username: &str,
    ) -> Self {
        let master = Zeroizing::new(master);
        let signing = SigningKey::from_bytes(&derive("cryptox 2026 account signing v1", &*master));
        let (sealing, sealing_public) =
            XWing::derive_keypair(&*derive("cryptox 2026 account sealing v1", &*master));
        let mut public = PublicKeyBundle {
            tenant_id: tenant_id.to_vec(),
            user_id: user_id.to_vec(),
            username: username.to_string(),
            ed25519_verifying_key: signing.verifying_key().to_bytes().to_vec(),
            sealing_public_key: sealing_public.to_bytes().to_vec(),
            key_version: FIRST_KEY_VERSION,
            self_signature: Vec::new(),
        };
        public.self_signature = signing
            .sign(&public.canonical_signing_bytes())
            .to_bytes()
            .to_vec();
        Self {
            master,
            signing,
            sealing,
            public,
        }
    }

    /// Восстанавливает ключи на устройстве, где секрет уже сохранен. `public` проверяется:
    /// сервер не может подсунуть владельцу чужие открытые ключи.
    pub fn restore(master: &[u8], public: &PublicKeyBundle) -> Result<Self, E2eeError> {
        let master = master
            .try_into()
            .map_err(|_| E2eeError::InvalidInput("секрет аккаунта"))?;
        let keys = Self::from_master(
            master,
            TenantId::from_slice(&public.tenant_id)?,
            UserId::from_slice(&public.user_id)?,
            &public.username,
        );
        if keys.public == *public {
            Ok(keys)
        } else {
            Err(E2eeError::UntrustedKeys)
        }
    }

    /// Главный секрет. На устройстве хранить только зашифрованным.
    #[must_use]
    pub fn master_secret(&self) -> &[u8; 32] {
        &self.master
    }

    #[must_use]
    pub const fn public(&self) -> &PublicKeyBundle {
        &self.public
    }

    pub(crate) fn sign(&self, message: &[u8]) -> Vec<u8> {
        self.signing.sign(message).to_bytes().to_vec()
    }
}

/// Проверяет, что ключи подписаны их владельцем и имеют верный вид.
pub fn verify_public_keys(public: &PublicKeyBundle) -> Result<(TenantId, UserId), E2eeError> {
    if public.sealing_public_key.len() != SEALING_KEY_LEN || public.key_version < FIRST_KEY_VERSION
    {
        return Err(E2eeError::UntrustedKeys);
    }
    verify_signature(
        public,
        &public.canonical_signing_bytes(),
        &public.self_signature,
    )
    .map_err(|_| E2eeError::UntrustedKeys)?;
    Ok((
        TenantId::from_slice(&public.tenant_id)?,
        UserId::from_slice(&public.user_id)?,
    ))
}

pub(crate) fn verify_signature(
    signer: &PublicKeyBundle,
    message: &[u8],
    signature: &[u8],
) -> Result<(), E2eeError> {
    let key = signer
        .ed25519_verifying_key
        .as_slice()
        .try_into()
        .ok()
        .and_then(|raw| VerifyingKey::from_bytes(raw).ok())
        .ok_or(E2eeError::BadSignature)?;
    let signature = Signature::from_slice(signature).map_err(|_| E2eeError::BadSignature)?;
    // `strict` отвергает слабые ключи, под которые подходит подпись почти любого сообщения
    key.verify_strict(message, &signature)
        .map_err(|_| E2eeError::BadSignature)
}

//! Ключи аккаунта.

use crate::{
    E2eeError, KeyChain,
    primitives::{Secret, derive, random},
    vault::{open_previous_master, seal_previous_master},
};
use cryptox_proto::{
    EncryptedVaultBlob, PublicKeyBundle, PublicKeyChainProto, SEALING_KEY_LEN, TenantId, UserId,
};
use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};
use hpke::{Kem as _, Serializable as _, kem::XWing};
use zeroize::Zeroizing;

pub(crate) type SealingPrivate = <XWing as hpke::Kem>::PrivateKey;

const FIRST_KEY_VERSION: u64 = 1;

/// Одна версия закрытых ключей. Все выводится из главного секрета.
#[derive(Clone)]
struct KeyVersion {
    master: Secret,
    signing: SigningKey,
    sealing: SealingPrivate,
}

impl KeyVersion {
    /// `owner`: чей это аккаунт. Ключи и подпись в возвращаемой записи новые.
    fn derive(master: Secret, owner: &PublicKeyBundle, version: u64) -> (Self, PublicKeyBundle) {
        let signing = SigningKey::from_bytes(&derive("cryptox 2026 account signing v1", &*master));
        let (sealing, sealing_public) =
            XWing::derive_keypair(&*derive("cryptox 2026 account sealing v1", &*master));
        let mut public = PublicKeyBundle {
            tenant_id: owner.tenant_id.clone(),
            user_id: owner.user_id.clone(),
            username: owner.username.clone(),
            ed25519_verifying_key: signing.verifying_key().to_bytes().to_vec(),
            sealing_public_key: sealing_public.to_bytes().to_vec(),
            key_version: version,
            self_signature: Vec::new(),
            handover_signature: Vec::new(),
        };
        public.self_signature = signing
            .sign(&public.canonical_signing_bytes())
            .to_bytes()
            .to_vec();
        let keys = Self {
            master,
            signing,
            sealing,
        };
        (keys, public)
    }

    /// Восстанавливает версию и сверяет ее с открытыми ключами.
    fn restore(master: &[u8], public: &PublicKeyBundle) -> Result<Self, E2eeError> {
        let master = master
            .try_into()
            .map(Zeroizing::new)
            .map_err(|_| E2eeError::InvalidInput("секрет аккаунта"))?;
        let (keys, derived) = Self::derive(master, public, public.key_version);
        if derived.fingerprint() == public.fingerprint() {
            Ok(keys)
        } else {
            Err(E2eeError::UntrustedKeys)
        }
    }
}

/// Закрытые ключи аккаунта. Живут только на устройстве владельца.
pub struct AccountKeys {
    current: KeyVersion,
    /// Прежние версии от старых к новым: ими открывается история.
    previous: Vec<KeyVersion>,
    /// Прежние главные секреты в том виде, в каком их хранит сервер.
    previous_masters: Vec<EncryptedVaultBlob>,
    chain: KeyChain,
}

impl AccountKeys {
    /// Новый аккаунт. `now_ms` входит в идентификатор пользователя.
    pub fn generate(tenant_id: TenantId, username: &str, now_ms: u64) -> Result<Self, E2eeError> {
        let owner = PublicKeyBundle {
            tenant_id: tenant_id.to_vec(),
            user_id: UserId::from_parts(now_ms, random()).to_vec(),
            username: username.to_string(),
            ..PublicKeyBundle::default()
        };
        let (current, public) =
            KeyVersion::derive(Zeroizing::new(random()), &owner, FIRST_KEY_VERSION);
        Ok(Self {
            current,
            previous: Vec::new(),
            previous_masters: Vec::new(),
            chain: KeyChain::verify(&PublicKeyChainProto {
                versions: vec![public],
            })?,
        })
    }

    /// Восстанавливает ключи на устройстве, где секрет уже сохранен. `chain` проверяется:
    /// сервер не может подсунуть владельцу чужие открытые ключи.
    pub fn restore(
        master: &[u8],
        chain: &KeyChain,
        previous_masters: &[EncryptedVaultBlob],
    ) -> Result<Self, E2eeError> {
        let versions: Vec<_> = chain.versions().collect();
        if previous_masters.len() + 1 != versions.len() {
            return Err(E2eeError::UntrustedKeys);
        }
        let current = KeyVersion::restore(master, chain.current())?;
        let mut previous = Vec::with_capacity(previous_masters.len());
        let mut newer = current.master.clone();
        // От новых к старым: каждый секрет открывает предыдущий
        for (public, sealed) in versions.iter().zip(previous_masters).rev() {
            let master = open_previous_master(&newer, public, sealed)?;
            let keys = KeyVersion::restore(&master, public)?;
            newer = keys.master.clone();
            previous.push(keys);
        }
        previous.reverse();
        Ok(Self {
            current,
            previous,
            previous_masters: previous_masters.to_vec(),
            chain: chain.clone(),
        })
    }

    /// Новые ключи взамен украденных. Аккаунт и история остаются: прежние ключи подписывают
    /// новые, а прежний секрет запирается новым.
    pub fn rotate(&self) -> Result<Self, E2eeError> {
        let old = self.public();
        let version = old.key_version.saturating_add(1);
        let (current, mut public) = KeyVersion::derive(Zeroizing::new(random()), old, version);
        public.handover_signature = self.sign(&public.canonical_handover_bytes());
        let mut previous_masters = self.previous_masters.clone();
        previous_masters.push(seal_previous_master(
            &current.master,
            old,
            &self.current.master,
        )?);
        let mut previous = self.previous.clone();
        previous.push(self.current.clone());
        Ok(Self {
            current,
            previous,
            previous_masters,
            chain: self.chain.extended(public)?,
        })
    }

    /// Главный секрет. На устройстве хранить только зашифрованным.
    #[must_use]
    pub fn master_secret(&self) -> &[u8; 32] {
        &self.current.master
    }

    /// Главные секреты всех версий, от новых к старым.
    pub(crate) fn master_secrets(&self) -> impl Iterator<Item = &[u8; 32]> {
        [&self.current]
            .into_iter()
            .chain(self.previous.iter().rev())
            .map(|keys| &*keys.master)
    }

    /// Прежние главные секреты, запертые следующими: их хранит сервер.
    #[must_use]
    pub fn previous_masters(&self) -> &[EncryptedVaultBlob] {
        &self.previous_masters
    }

    /// Действующие открытые ключи.
    #[must_use]
    pub const fn public(&self) -> &PublicKeyBundle {
        self.chain.current()
    }

    #[must_use]
    pub const fn chain(&self) -> &KeyChain {
        &self.chain
    }

    /// Закрытый ключ, на который запечатывали ключи чатов при этой версии.
    pub(crate) fn sealing_key(&self, version: u64) -> Option<&SealingPrivate> {
        self.chain
            .versions()
            .zip(self.previous.iter().chain([&self.current]))
            .find(|(public, _)| public.key_version == version)
            .map(|(_, keys)| &keys.sealing)
    }

    pub(crate) fn sign(&self, message: &[u8]) -> Vec<u8> {
        self.current.signing.sign(message).to_bytes().to_vec()
    }
}

/// Проверяет, что ключи подписаны их владельцем и имеют верный вид.
pub fn verify_public_keys(public: &PublicKeyBundle) -> Result<(TenantId, UserId), E2eeError> {
    if public.sealing_public_key.len() != SEALING_KEY_LEN || public.key_version < FIRST_KEY_VERSION
    {
        return Err(E2eeError::UntrustedKeys);
    }
    verify_signature_with(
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

pub(crate) fn verify_signature_with(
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

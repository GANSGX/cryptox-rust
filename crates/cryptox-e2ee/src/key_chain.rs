//! Цепочка открытых ключей человека: каждые следующие подписаны предыдущими.

use crate::{
    E2eeError,
    account::{verify_public_keys, verify_signature_with},
};
use cryptox_proto::{PublicKeyBundle, PublicKeyChainProto};

/// Больше замен за жизнь аккаунта не бывает, а разбор длинной цепочки занял бы устройство.
const MAX_VERSIONS: usize = 1_000;

/// Проверенная цепочка. Собрать ее из непроверенных ключей нельзя.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeyChain {
    previous: Vec<PublicKeyBundle>,
    current: PublicKeyBundle,
}

impl KeyChain {
    pub fn verify(chain: &PublicKeyChainProto) -> Result<Self, E2eeError> {
        let (current, previous) = chain
            .versions
            .split_last()
            .filter(|_| chain.versions.len() <= MAX_VERSIONS)
            .ok_or(E2eeError::UntrustedKeys)?;
        for (number, keys) in (1u64..).zip(&chain.versions) {
            verify_public_keys(keys)?;
            if keys.key_version != number {
                return Err(E2eeError::UntrustedKeys);
            }
        }
        for pair in chain.versions.windows(2) {
            if let [old, new] = pair {
                verify_handover(old, new)?;
            }
        }
        Ok(Self {
            previous: previous.to_vec(),
            current: current.clone(),
        })
    }

    #[must_use]
    pub const fn current(&self) -> &PublicKeyBundle {
        &self.current
    }

    /// Все версии, от старых к новым.
    pub fn versions(&self) -> impl DoubleEndedIterator<Item = &PublicKeyBundle> {
        self.previous.iter().chain([&self.current])
    }

    /// Ключи с этим отпечатком, действующие или прежние.
    #[must_use]
    pub fn find(&self, fingerprint: &[u8]) -> Option<&PublicKeyBundle> {
        self.versions()
            .find(|keys| keys.fingerprint() == fingerprint)
    }

    #[must_use]
    pub fn to_proto(&self) -> PublicKeyChainProto {
        PublicKeyChainProto {
            versions: self.versions().cloned().collect(),
        }
    }

    /// Та же цепочка с новыми ключами в конце.
    pub fn extended(&self, next: PublicKeyBundle) -> Result<Self, E2eeError> {
        let mut chain = self.to_proto();
        chain.versions.push(next);
        Self::verify(&chain)
    }
}

/// Проверяет, что прежний владелец сам передал аккаунт новым ключам.
pub fn verify_handover(old: &PublicKeyBundle, new: &PublicKeyBundle) -> Result<(), E2eeError> {
    let is_same_person = old.tenant_id == new.tenant_id
        && old.user_id == new.user_id
        && old.username == new.username
        && old.key_version.checked_add(1) == Some(new.key_version);
    if !is_same_person {
        return Err(E2eeError::UntrustedKeys);
    }
    verify_signature_with(
        old,
        &new.canonical_handover_bytes(),
        &new.handover_signature,
    )
    .map_err(|_| E2eeError::UntrustedKeys)
}

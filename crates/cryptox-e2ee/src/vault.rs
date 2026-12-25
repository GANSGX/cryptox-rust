//! Сейфы главного секрета и личные данные аккаунта.

use crate::{
    AccountKeys, E2eeError, KeyChain,
    primitives::{Secret, derive, open, seal},
};
use cryptox_proto::{CredentialKind, EncryptedVaultBlob, PublicKeyBundle, push_field};
use zeroize::Zeroizing;

fn aad(purpose: &str, blob: &EncryptedVaultBlob, username: &str) -> Vec<u8> {
    let mut aad = b"cryptox.vault.v1".to_vec();
    for field in [
        purpose.as_bytes(),
        &blob.tenant_id,
        &blob.user_id,
        username.as_bytes(),
        &blob.vault_version.to_be_bytes(),
    ] {
        push_field(&mut aad, field);
    }
    aad
}

fn seal_blob(
    key: &Secret,
    purpose: &str,
    owner: &PublicKeyBundle,
    version: u64,
    plaintext: &[u8],
) -> Result<EncryptedVaultBlob, E2eeError> {
    let mut blob = EncryptedVaultBlob {
        tenant_id: owner.tenant_id.clone(),
        user_id: owner.user_id.clone(),
        vault_version: version,
        ..EncryptedVaultBlob::default()
    };
    let (nonce, ciphertext) = seal(key, &aad(purpose, &blob, &owner.username), plaintext)?;
    blob.nonce = nonce.to_vec();
    blob.encrypted_payload = ciphertext;
    Ok(blob)
}

fn vault_key(export_key: &[u8]) -> Secret {
    derive("cryptox 2026 vault v1", export_key)
}

/// Запирает главный секрет ключом, который `OPAQUE` вывел из пароля или ключа восстановления.
pub(crate) fn seal_master(
    account: &AccountKeys,
    kind: CredentialKind,
    export_key: &[u8],
) -> Result<EncryptedVaultBlob, E2eeError> {
    seal_blob(
        &vault_key(export_key),
        kind.label(),
        account.public(),
        account.public().key_version,
        account.master_secret(),
    )
}

pub(crate) fn open_master(
    chain: &KeyChain,
    previous_masters: &[EncryptedVaultBlob],
    kind: CredentialKind,
    export_key: &[u8],
    vault: &EncryptedVaultBlob,
) -> Result<AccountKeys, E2eeError> {
    let master = open(
        &vault_key(export_key),
        &vault.nonce,
        &aad(kind.label(), vault, &chain.current().username),
        &vault.encrypted_payload,
    )?;
    AccountKeys::restore(&master, chain, previous_masters)
}

const PREVIOUS_MASTER: &str = "previous-master";

fn previous_master_key(newer: &Secret) -> Secret {
    derive("cryptox 2026 previous master v1", newer.as_slice())
}

/// Запирает прежний главный секрет следующим.
pub(crate) fn seal_previous_master(
    newer: &Secret,
    old: &PublicKeyBundle,
    old_master: &Secret,
) -> Result<EncryptedVaultBlob, E2eeError> {
    seal_blob(
        &previous_master_key(newer),
        PREVIOUS_MASTER,
        old,
        old.key_version,
        old_master.as_slice(),
    )
}

pub(crate) fn open_previous_master(
    newer: &Secret,
    old: &PublicKeyBundle,
    sealed: &EncryptedVaultBlob,
) -> Result<Zeroizing<Vec<u8>>, E2eeError> {
    open(
        &previous_master_key(newer),
        &sealed.nonce,
        &aad(PREVIOUS_MASTER, sealed, &old.username),
        &sealed.encrypted_payload,
    )
}

const PRIVATE_DATA: &str = "private-data";

fn private_data_key(master: &[u8; 32]) -> Secret {
    derive("cryptox 2026 private data v1", master)
}

/// Столько раз можно сохранить личные данные, пока действуют одни ключи аккаунта.
const VERSIONS_PER_KEY: u64 = 1 << 20;

/// Номер, с которого начинаются личные данные при этой версии ключей. У следующей он всегда
/// больше, поэтому запоздалая запись со старого устройства не затрет новые данные.
#[must_use]
pub const fn first_private_version(key_version: u64) -> u64 {
    key_version
        .saturating_sub(1)
        .saturating_mul(VERSIONS_PER_KEY)
        .saturating_add(1)
}

/// Личные данные, общие для всех устройств аккаунта: например, запомненные ключи собеседников.
pub fn seal_private_data(
    account: &AccountKeys,
    version: u64,
    plaintext: &[u8],
) -> Result<EncryptedVaultBlob, E2eeError> {
    let key = private_data_key(account.master_secret());
    seal_blob(&key, PRIVATE_DATA, account.public(), version, plaintext)
}

/// Запертые прежними ключами не подойдут: их мог испортить тот, кто украл пароль.
pub fn open_private_data(
    account: &AccountKeys,
    blob: &EncryptedVaultBlob,
) -> Result<Zeroizing<Vec<u8>>, E2eeError> {
    let aad = aad(PRIVATE_DATA, blob, &account.public().username);
    let key = private_data_key(account.master_secret());
    open(&key, &blob.nonce, &aad, &blob.encrypted_payload)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;
    use cryptox_proto::TenantId;

    #[test]
    fn a_vault_opens_only_with_its_own_key() {
        let account = AccountKeys::generate(TenantId::new_v7(), "anna", 1).unwrap();
        let vault = seal_master(&account, CredentialKind::Password, b"key of anna").unwrap();
        let open = |kind, key: &[u8]| open_master(account.chain(), &[], kind, key, &vault);
        assert!(open(CredentialKind::Password, b"key of anna").is_ok());
        assert!(open(CredentialKind::Password, b"key of a thief").is_err());
        assert!(open(CredentialKind::RecoveryKey, b"key of anna").is_err());
        assert_eq!(vault.vault_version, account.public().key_version);
    }

    #[test]
    fn a_previous_secret_opens_only_with_the_next_one() {
        let account = AccountKeys::generate(TenantId::new_v7(), "anna", 1).unwrap();
        let (newer, stranger) = (Zeroizing::new([1; 32]), Zeroizing::new([2; 32]));
        let old_master = Zeroizing::new([3; 32]);
        let sealed = seal_previous_master(&newer, account.public(), &old_master).unwrap();
        let open = |key| open_previous_master(key, account.public(), &sealed);
        assert_eq!(*open(&newer).unwrap(), *old_master);
        assert!(open(&stranger).is_err());
    }
}

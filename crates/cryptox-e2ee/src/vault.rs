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

/// Личные данные, общие для всех устройств аккаунта: например, запомненные ключи собеседников.
pub fn seal_private_data(
    account: &AccountKeys,
    version: u64,
    plaintext: &[u8],
) -> Result<EncryptedVaultBlob, E2eeError> {
    let key = private_data_key(account.master_secret());
    seal_blob(&key, PRIVATE_DATA, account.public(), version, plaintext)
}

fn open_private_with(
    master: &[u8; 32],
    account: &AccountKeys,
    blob: &EncryptedVaultBlob,
) -> Result<Zeroizing<Vec<u8>>, E2eeError> {
    let aad = aad(PRIVATE_DATA, blob, &account.public().username);
    let key = private_data_key(master);
    open(&key, &blob.nonce, &aad, &blob.encrypted_payload)
}

pub fn open_private_data(
    account: &AccountKeys,
    blob: &EncryptedVaultBlob,
) -> Result<Zeroizing<Vec<u8>>, E2eeError> {
    open_private_with(account.master_secret(), account, blob)
}

/// Открывает данные, запертые до смены ключей. Их мог подменить тот, кто знает прежний секрет,
/// поэтому верить им можно только в момент самой смены.
pub fn open_previous_private_data(
    account: &AccountKeys,
    blob: &EncryptedVaultBlob,
) -> Result<Zeroizing<Vec<u8>>, E2eeError> {
    account
        .master_secrets()
        .skip(1)
        .find_map(|master| open_private_with(master, account, blob).ok())
        .ok_or(E2eeError::Undecryptable)
}

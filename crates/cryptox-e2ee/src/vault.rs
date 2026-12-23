//! Сейфы главного секрета и личные данные аккаунта.

use crate::{
    AccountKeys, E2eeError,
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
        1,
        account.master_secret(),
    )
}

pub(crate) fn open_master(
    public: &PublicKeyBundle,
    kind: CredentialKind,
    export_key: &[u8],
    vault: &EncryptedVaultBlob,
) -> Result<AccountKeys, E2eeError> {
    let master = open(
        &vault_key(export_key),
        &vault.nonce,
        &aad(kind.label(), vault, &public.username),
        &vault.encrypted_payload,
    )?;
    AccountKeys::restore(&master, public)
}

const PRIVATE_DATA: &str = "private-data";

fn private_data_key(account: &AccountKeys) -> Secret {
    derive("cryptox 2026 private data v1", account.master_secret())
}

/// Личные данные, общие для всех устройств аккаунта: например, запомненные ключи собеседников.
pub fn seal_private_data(
    account: &AccountKeys,
    version: u64,
    plaintext: &[u8],
) -> Result<EncryptedVaultBlob, E2eeError> {
    let key = private_data_key(account);
    seal_blob(&key, PRIVATE_DATA, account.public(), version, plaintext)
}

pub fn open_private_data(
    account: &AccountKeys,
    blob: &EncryptedVaultBlob,
) -> Result<Zeroizing<Vec<u8>>, E2eeError> {
    open(
        &private_data_key(account),
        &blob.nonce,
        &aad(PRIVATE_DATA, blob, &account.public().username),
        &blob.encrypted_payload,
    )
}

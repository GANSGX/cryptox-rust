//! Регистрация аккаунтов, облачный сейф и смена пароля.

use crate::{AuthVaultError, AuthVaultService, StoredUserAccount};
use cryptox_core::UserIdentity;
use cryptox_proto::{
    EncryptedVaultBlob, PublicKeyBundle, RegisterUserRequest, SignedSessionToken, TenantId, UserId,
};
use ed25519_dalek::VerifyingKey;

impl AuthVaultService {
    pub(crate) fn validate_username(username: &str) -> Result<String, AuthVaultError> {
        let norm = username.trim().to_ascii_lowercase();
        if norm.len() < 3 || norm.len() > 32 {
            return Err(AuthVaultError::InvalidUsernameFormat);
        }
        if !norm
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
        {
            return Err(AuthVaultError::InvalidUsernameFormat);
        }
        Ok(norm)
    }

    /// Регистрирует нового сотрудника в организации (`Zero-Knowledge Registration`).
    /// Сервер проверяет самоподпись `PublicKeyBundle` и целостность заголовков `EncryptedVaultBlob`,
    /// но никогда не получает пароль или ключ расшифровки сейфа.
    pub fn register_user(&self, req: RegisterUserRequest) -> Result<(), AuthVaultError> {
        // У нового аккаунта сейф всегда первой версии
        if req
            .initial_vault_blob
            .as_ref()
            .is_some_and(|v| v.vault_version != 1)
        {
            return Err(AuthVaultError::UnauthorizedAccess);
        }
        self.insert_account(req)
    }

    /// Возвращает в память аккаунт, сохраненный на диске. После смены пароля версия сейфа
    /// больше единицы, поэтому `register_user` для восстановления не подходит.
    pub fn restore_registered_user(&self, req: RegisterUserRequest) -> Result<(), AuthVaultError> {
        self.insert_account(req)
    }

    pub(crate) fn insert_account(&self, req: RegisterUserRequest) -> Result<(), AuthVaultError> {
        self.check_available()?;

        let tenant_id = TenantId::from_slice(&req.tenant_id)?;
        let user_id = UserId::from_slice(&req.user_id)?;
        let username = Self::validate_username(&req.username)?;

        let vk_bytes: [u8; 32] = req
            .auth_verifying_key
            .as_slice()
            .try_into()
            .map_err(|_| AuthVaultError::InvalidCredentials)?;
        let auth_verifying_key =
            VerifyingKey::from_bytes(&vk_bytes).map_err(|_| AuthVaultError::InvalidCredentials)?;

        let bundle = req
            .public_key_bundle
            .ok_or(AuthVaultError::InvalidCredentials)?;
        let (bundle_user_id, _, _) = UserIdentity::verify_peer_bundle(tenant_id, &bundle)?;
        if bundle_user_id != user_id {
            return Err(AuthVaultError::UnauthorizedAccess);
        }

        let vault_blob = req
            .initial_vault_blob
            .ok_or(AuthVaultError::InvalidCredentials)?;
        let vault_tenant = TenantId::from_slice(&vault_blob.tenant_id)?;
        let vault_user = UserId::from_slice(&vault_blob.user_id)?;
        if vault_tenant != tenant_id || vault_user != user_id || vault_blob.vault_version == 0 {
            return Err(AuthVaultError::UnauthorizedAccess);
        }

        // Атомарная проверка уникальности @username внутри компании
        match self.username_index.entry((tenant_id, username.clone())) {
            dashmap::mapref::entry::Entry::Occupied(_) => {
                return Err(AuthVaultError::UserAlreadyExists);
            }
            dashmap::mapref::entry::Entry::Vacant(vacant_uname) => {
                if self.accounts_by_id.contains_key(&(tenant_id, user_id)) {
                    return Err(AuthVaultError::UserAlreadyExists);
                }
                vacant_uname.insert(user_id);
            }
        }

        let auth_argon2_salt = vault_blob.argon2_salt.clone();
        let auth_m_cost_kib = vault_blob.argon2_m_cost_kib;
        let auth_t_cost = vault_blob.argon2_t_cost;
        let auth_p_cost = vault_blob.argon2_p_cost;

        self.accounts_by_id.insert(
            (tenant_id, user_id),
            StoredUserAccount {
                tenant_id,
                user_id,
                username,
                auth_verifying_key,
                auth_argon2_salt,
                auth_m_cost_kib,
                auth_t_cost,
                auth_p_cost,
                public_key_bundle: bundle,
                vault_blob,
            },
        );

        Ok(())
    }

    /// Обновляет зашифрованный облачный сейф сотрудника (`EncryptedVaultBlob`) с защитой
    /// от отката версий (`Optimistic Concurrency Control`: `new_version == current_version + 1`).
    pub fn push_vault_update(
        &self,
        token: &SignedSessionToken,
        new_blob: EncryptedVaultBlob,
        now_ms: u64,
    ) -> Result<u64, AuthVaultError> {
        self.check_available()?;

        let claims = self.verifier.verify_token(token, now_ms)?;
        let blob_tenant = TenantId::from_slice(&new_blob.tenant_id)?;
        let blob_user = UserId::from_slice(&new_blob.user_id)?;

        // Пользователь может обновлять ТОЛЬКО собственный сейф внутри своей организации
        if blob_tenant != claims.tenant_id || blob_user != claims.user_id {
            return Err(AuthVaultError::UnauthorizedAccess);
        }

        let mut account = self
            .accounts_by_id
            .get_mut(&(claims.tenant_id, claims.user_id))
            .ok_or(AuthVaultError::UserNotFound)?;

        let current_version = account.vault_blob.vault_version;
        if new_blob.vault_version != current_version.saturating_add(1) {
            return Err(AuthVaultError::VaultVersionRollback {
                current: current_version,
                attempted: new_blob.vault_version,
            });
        }

        let updated_version = new_blob.vault_version;
        account.vault_blob = new_blob;
        Ok(updated_version)
    }

    /// Скачивает актуальный зашифрованный облачный сейф `EncryptedVaultBlob` по активному токену.
    pub fn pull_vault(
        &self,
        token: &SignedSessionToken,
        now_ms: u64,
    ) -> Result<EncryptedVaultBlob, AuthVaultError> {
        self.check_available()?;

        let claims = self.verifier.verify_token(token, now_ms)?;
        let account = self
            .accounts_by_id
            .get(&(claims.tenant_id, claims.user_id))
            .ok_or(AuthVaultError::UserNotFound)?;

        Ok(account.vault_blob.clone())
    }

    /// Возвращает публичные данные аккаунта (`username`, `PublicKeyBundle`) для синхронизации с `user-directory-svc`.
    pub fn get_public_bundle(
        &self,
        tenant_id: TenantId,
        user_id: UserId,
    ) -> Result<(String, PublicKeyBundle), AuthVaultError> {
        self.check_available()?;
        let acc = self
            .accounts_by_id
            .get(&(tenant_id, user_id))
            .ok_or(AuthVaultError::UserNotFound)?;
        Ok((acc.username.clone(), acc.public_key_bundle.clone()))
    }

    /// Ротация публичного ключа аутентификации `auth_verifying_key` и перешифрованного сейфа `EncryptedVaultBlob`
    /// после успешного Zero-Knowledge восстановления доступа через резервный `Recovery Key`.
    pub fn rotate_password_and_vault(
        &self,
        tenant_id: TenantId,
        username: &str,
        new_auth_verifying_key: &[u8],
        new_vault_blob: EncryptedVaultBlob,
    ) -> Result<u64, AuthVaultError> {
        self.check_available()?;
        let norm = Self::validate_username(username.trim().trim_start_matches('@'))?;
        let user_id = *self
            .username_index
            .get(&(tenant_id, norm))
            .ok_or(AuthVaultError::UserNotFound)?;

        let vk_bytes: [u8; 32] = new_auth_verifying_key
            .try_into()
            .map_err(|_| AuthVaultError::InvalidCredentials)?;
        let verifying_key =
            VerifyingKey::from_bytes(&vk_bytes).map_err(|_| AuthVaultError::InvalidCredentials)?;

        let mut account = self
            .accounts_by_id
            .get_mut(&(tenant_id, user_id))
            .ok_or(AuthVaultError::UserNotFound)?;

        let current_version = account.vault_blob.vault_version;
        if new_vault_blob.vault_version != current_version.saturating_add(1) {
            return Err(AuthVaultError::VaultVersionRollback {
                current: current_version,
                attempted: new_vault_blob.vault_version,
            });
        }

        let updated_version = new_vault_blob.vault_version;
        account.auth_verifying_key = verifying_key;
        account
            .auth_argon2_salt
            .clone_from(&new_vault_blob.argon2_salt);
        account.auth_m_cost_kib = new_vault_blob.argon2_m_cost_kib;
        account.auth_t_cost = new_vault_blob.argon2_t_cost;
        account.auth_p_cost = new_vault_blob.argon2_p_cost;
        account.vault_blob = new_vault_blob;
        drop(account);

        self.brute_force_tracker.remove(&(tenant_id, user_id));
        Ok(updated_version)
    }
}

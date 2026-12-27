//! Учетные записи: регистрация, загрузка с диска и смена пароля.

use crate::{AuthVaultError, AuthVaultService, StoredCredentials, attempts::AttemptKey};
use cryptox_e2ee::{
    password::{OpaqueSuite, credential_id},
    verify_public_keys,
};
use cryptox_proto::{CredentialKind, RegisterUserRequest, TenantId, UserId};
use dashmap::mapref::entry::Entry;
use opaque_ke::{RegistrationRequest, RegistrationUpload, ServerRegistration};

/// Номер пароля аккаунта.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CredentialsVersion(u64);

fn validate_username(username: &str) -> Result<(), AuthVaultError> {
    let is_valid = (3..=32).contains(&username.len())
        && username
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_');
    if is_valid {
        Ok(())
    } else {
        Err(AuthVaultError::InvalidUsernameFormat)
    }
}

/// Приводит последнее сообщение установки пароля к записи, которая хранится на сервере.
fn stored_record(upload: &[u8]) -> Result<Vec<u8>, AuthVaultError> {
    RegistrationUpload::<OpaqueSuite>::deserialize(upload)
        .map(|upload| ServerRegistration::finish(upload).serialize().to_vec())
        .map_err(|_| AuthVaultError::InvalidCredentials)
}

impl AuthVaultService {
    /// Ответ на первое сообщение установки пароля или ключа восстановления.
    pub fn start_enrollment(
        &self,
        username: &str,
        kind: CredentialKind,
        request: &[u8],
    ) -> Result<Vec<u8>, AuthVaultError> {
        self.check_available()?;
        validate_username(username)?;
        let request = RegistrationRequest::<OpaqueSuite>::deserialize(request)
            .map_err(|_| AuthVaultError::InvalidCredentials)?;
        ServerRegistration::<OpaqueSuite>::start(
            &self.opaque_setup(),
            request,
            &credential_id(kind, username),
        )
        .map(|reply| reply.message.serialize().to_vec())
        .map_err(|_| AuthVaultError::InvalidCredentials)
    }

    /// Проверяет подпись ключей и занимает имя. Подходит и для нового аккаунта, и для загрузки
    /// с диска. Возвращает записи, которые надо сохранить.
    pub fn register_user(
        &self,
        req: &RegisterUserRequest,
    ) -> Result<(TenantId, UserId), AuthVaultError> {
        self.check_available()?;
        let keys = req
            .public_key_bundle
            .as_ref()
            .ok_or(AuthVaultError::InvalidCredentials)?;
        validate_username(&keys.username)?;
        let (tenant_id, user_id) = verify_public_keys(keys)?;
        let credentials = StoredCredentials {
            user_id,
            version: CredentialsVersion::default(),
            password_record: stored_record(&req.password_record)?,
            recovery_record: stored_record(&req.recovery_record)?,
        };

        let Entry::Vacant(name) = self.accounts.entry((tenant_id, keys.username.clone())) else {
            return Err(AuthVaultError::UserAlreadyExists);
        };
        let Entry::Vacant(id) = self.user_ids.entry((tenant_id, user_id)) else {
            return Err(AuthVaultError::UserAlreadyExists);
        };
        id.insert(keys.username.clone());
        name.insert(credentials);
        Ok((tenant_id, user_id))
    }

    /// Освобождает имя, если новый аккаунт не удалось сохранить на диск.
    pub fn forget_user(&self, tenant_id: TenantId, username: &str) {
        if let Some((_, account)) = self.accounts.remove(&(tenant_id, username.to_string())) {
            self.user_ids.remove(&(tenant_id, account.user_id));
        }
    }

    /// Проверяет запись нового пароля до сохранения на диск.
    pub fn validate_record(record: &[u8]) -> Result<(), AuthVaultError> {
        stored_record(record).map(|_| ())
    }

    /// Действует ли еще пароль, с которым начали вход.
    #[must_use]
    pub fn is_current(
        &self,
        tenant_id: TenantId,
        username: &str,
        version: CredentialsVersion,
    ) -> bool {
        self.accounts
            .get(&(tenant_id, username.to_string()))
            .is_some_and(|account| account.version == version)
    }

    /// Меняет пароль и запись ключа восстановления вместе: обе открывают новый секрет. Входы,
    /// начатые с прежними, уже не завершатся.
    pub fn replace_credentials(
        &self,
        tenant_id: TenantId,
        username: &str,
        password_record: &[u8],
        recovery_record: &[u8],
    ) -> Result<(), AuthVaultError> {
        let recovery_record = stored_record(recovery_record)?;
        self.set_password(tenant_id, username, password_record, Some(recovery_record))
    }

    /// Меняет только пароль, ключ восстановления остается прежним. Входы, начатые со старым
    /// паролем, уже не завершатся.
    pub fn replace_password(
        &self,
        tenant_id: TenantId,
        username: &str,
        password_record: &[u8],
    ) -> Result<(), AuthVaultError> {
        self.set_password(tenant_id, username, password_record, None)
    }

    fn set_password(
        &self,
        tenant_id: TenantId,
        username: &str,
        password_record: &[u8],
        recovery_record: Option<Vec<u8>>,
    ) -> Result<(), AuthVaultError> {
        let password_record = stored_record(password_record)?;
        let key = (tenant_id, username.to_string());
        {
            let mut account = self
                .accounts
                .get_mut(&key)
                .ok_or(AuthVaultError::UserNotFound)?;
            account.version.0 += 1;
            account.password_record = password_record;
            if let Some(record) = recovery_record {
                account.recovery_record = record;
            }
        }
        self.attempts.forget(&AttemptKey {
            tenant_id,
            username: key.1,
            device: None,
        });
        Ok(())
    }
}

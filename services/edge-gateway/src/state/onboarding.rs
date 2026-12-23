//! Создание аккаунта и смена пароля. Паролей и закрытых ключей сервер не получает.

use super::{Account, GatewayState};
use auth_vault_svc::{AuthVaultError, AuthVaultService};
use cryptox_proto::{
    EncryptedVaultBlob, NONCE_LEN, PersistedUserAccountProto, PublicKeyBundle, RegisterUserRequest,
};
use dashmap::mapref::entry::Entry;
use std::sync::Arc;

/// В сейфе лежит один 32-байтный секрет.
const MAX_VAULT_BYTES: usize = 256;

/// Новый пароль: запись `OPAQUE` и сейф, который он открывает.
pub struct NewPassword {
    pub record: Vec<u8>,
    pub vault: EncryptedVaultBlob,
}

pub struct NewAccount {
    pub keys: PublicKeyBundle,
    pub display_name: String,
    pub email: String,
    pub password: NewPassword,
    pub recovery: NewPassword,
}

fn check_vault(vault: &EncryptedVaultBlob, keys: &PublicKeyBundle) -> Result<(), String> {
    let is_valid = vault.tenant_id == keys.tenant_id
        && vault.user_id == keys.user_id
        && vault.nonce.len() == NONCE_LEN
        && (1..=MAX_VAULT_BYTES).contains(&vault.encrypted_payload.len());
    if is_valid {
        Ok(())
    } else {
        Err("Некорректные данные аккаунта".to_string())
    }
}

fn register_error(e: AuthVaultError) -> String {
    match e {
        AuthVaultError::UserAlreadyExists => "Имя пользователя уже занято".to_string(),
        AuthVaultError::ServiceUnavailable => {
            "Регистрация временно недоступна, попробуйте позже".to_string()
        }
        other => {
            tracing::warn!(error = %other, "регистрация отклонена");
            "Некорректные данные аккаунта".to_string()
        }
    }
}

impl GatewayState {
    /// Создает аккаунт по данным, которые подготовило устройство.
    pub fn create_account(&self, new: NewAccount) -> Result<Arc<Account>, String> {
        if new.keys.tenant_id != self.tenant_id.to_vec() {
            return Err("Некорректные данные аккаунта".to_string());
        }
        check_vault(&new.password.vault, &new.keys)?;
        check_vault(&new.recovery.vault, &new.keys)?;

        let (username, email) = (new.keys.username.clone(), new.email.clone());
        // Почта резервируется до создания аккаунта, иначе две одновременные регистрации
        // заняли бы ее обе
        if !email.is_empty() {
            match self.email_to_username.entry(email.clone()) {
                Entry::Occupied(_) => {
                    return Err(
                        "Аккаунт с такой электронной почтой уже зарегистрирован".to_string()
                    );
                }
                Entry::Vacant(slot) => {
                    slot.insert(username.clone());
                }
            }
        }
        let created = self.create_reserved_account(new);
        if created.is_err() && !email.is_empty() {
            self.email_to_username
                .remove_if(&email, |_, owner| *owner == username);
        }
        created
    }

    fn create_reserved_account(&self, new: NewAccount) -> Result<Arc<Account>, String> {
        let auth = self.gateway.auth_service();
        // Занимает имя: из двух одновременных регистраций пройдет одна
        auth.register_user(&RegisterUserRequest {
            public_key_bundle: Some(new.keys.clone()),
            password_record: new.password.record.clone(),
            recovery_record: new.recovery.record.clone(),
        })
        .map_err(register_error)?;

        let record = PersistedUserAccountProto {
            tenant_id: new.keys.tenant_id.clone(),
            user_id: new.keys.user_id.clone(),
            username: new.keys.username.clone(),
            display_name: new.display_name,
            email: new.email,
            public_key_bundle: Some(new.keys),
            password_record: new.password.record,
            password_vault: Some(new.password.vault),
            recovery_record: new.recovery.record,
            recovery_vault: Some(new.recovery.vault),
            ..PersistedUserAccountProto::default()
        };
        let username = record.username.clone();
        if let Err(e) = self.storage.put_user_account(&record) {
            tracing::error!(error = %e, "не удалось сохранить новый аккаунт");
            auth.forget_user(self.tenant_id, &username);
            return Err("Не удалось сохранить аккаунт".to_string());
        }
        let account = self.activate_account(record)?;
        // Без каталога человека временно не найти поиском, при следующем входе запись появится
        if let Err(e) = self.publish_to_directory(&account) {
            tracing::warn!(error = %e, "новый аккаунт не добавлен в поиск");
        }
        Ok(account)
    }

    /// Меняет пароль. Главный секрет аккаунта остается прежним, поэтому история не теряется.
    pub fn set_password(&self, account: &Account, new: NewPassword) -> Result<(), String> {
        check_vault(&new.vault, &account.keys)?;
        AuthVaultService::validate_record(&new.record)
            .map_err(|_| "Некорректные данные нового пароля".to_string())?;
        // Сначала диск: если запись не удалась, действует прежний пароль
        self.update_account(account, |record| {
            record.password_record.clone_from(&new.record);
            record.password_vault = Some(new.vault);
        })?;
        self.gateway
            .auth_service()
            .replace_password(self.tenant_id, &account.username, &new.record)
            .map_err(|e| {
                tracing::error!(error = %e, "новый пароль сохранен, но пока не действует");
                "Вход временно недоступен, попробуйте позже".to_string()
            })
    }
}

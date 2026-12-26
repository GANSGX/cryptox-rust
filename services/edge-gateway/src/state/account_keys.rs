//! Ключи аккаунтов: запись в открытый журнал и замена после взлома.

use super::{Account, GatewayState, NewPassword, onboarding::check_vault};
use auth_vault_svc::AuthVaultService;
use cryptox_e2ee::KeyChain;
use cryptox_proto::{EncryptedVaultBlob, PublicKeyBundle};
use std::sync::Arc;

/// Все, что устройство подготовило при сбросе пароля.
pub struct AccountRecovery {
    pub keys: PublicKeyBundle,
    /// Прежний главный секрет, запертый новым.
    pub previous_master: EncryptedVaultBlob,
    pub password: NewPassword,
    pub recovery: NewPassword,
    /// Личные данные, запертые новыми ключами.
    pub private_data: EncryptedVaultBlob,
}

/// Прежние ключи хранятся вечно и уходят каждому собеседнику, поэтому менять их без конца нельзя.
const MAX_KEY_CHANGES: usize = 5;
const KEY_CHANGES_PERIOD_MS: u64 = 24 * 60 * 60 * 1000;

/// `changes`: время последних смен, от старых к новым.
fn check_key_changes(changes: &[u64], now_ms: u64) -> Result<(), String> {
    let is_recent = |at: &&u64| now_ms.saturating_sub(**at) < KEY_CHANGES_PERIOD_MS;
    if changes.iter().filter(is_recent).count() < MAX_KEY_CHANGES {
        return Ok(());
    }
    Err("Пароль сегодня меняли слишком много раз. Попробуйте завтра".to_string())
}

impl Account {
    /// Можно ли сейчас сменить пароль и ключи.
    pub fn check_key_changes(&self) -> Result<(), String> {
        self.read(|record| check_key_changes(&record.key_changes_ms, GatewayState::now_ms()))
    }
}

impl GatewayState {
    /// Записывает действующие ключи в журнал. Уже записанные пропускаются.
    pub fn log_keys(&self, account: &Account) -> Result<(), String> {
        let keys = account.keys().current().clone();
        self.key_log.publish(&[keys], Self::now_ms()).map_err(|e| {
            crate::telemetry::note_failure();
            tracing::error!(error = %e, "ключи не записаны в журнал");
            "Не удалось записать ключи, попробуйте позже".to_string()
        })
    }

    /// Меняет ключи аккаунта, пароль, сейфы и личные данные одной записью. Прежние ключи знает тот, кто
    /// взломал аккаунт: новых сообщений они больше не откроют. Все сессии завершаются.
    pub fn replace_keys(&self, account: &Account, new: AccountRecovery) -> Result<(), String> {
        let bad = || "Некорректные данные аккаунта".to_string();
        // Журнал обязан знать прежние ключи раньше новых, иначе в нем пропадет версия
        self.log_keys(account)?;
        for credential in [&new.password, &new.recovery] {
            check_vault(&credential.vault, &new.keys)?;
            AuthVaultService::validate_record(&credential.record).map_err(|_| bad())?;
        }
        check_vault(&new.previous_master, &new.keys)?;

        let is_active = {
            let mut record = account.lock_record();
            let now_ms = Self::now_ms();
            check_key_changes(&record.key_changes_ms, now_ms)?;
            let chain = account.keys().extended(new.keys).map_err(|_| bad())?;
            let mut updated = record.clone();
            updated
                .previous_keys
                .extend(updated.public_key_bundle.take());
            updated.public_key_bundle = Some(chain.current().clone());
            updated.previous_masters.push(new.previous_master);
            updated.key_changes_ms.push(now_ms);
            let extra = updated.key_changes_ms.len().saturating_sub(MAX_KEY_CHANGES);
            updated.key_changes_ms.drain(..extra);
            updated.password_record.clone_from(&new.password.record);
            updated.password_vault = Some(new.password.vault);
            updated.recovery_record.clone_from(&new.recovery.record);
            updated.recovery_vault = Some(new.recovery.vault);
            // Сначала диск: если запись не удалась, действует все прежнее
            self.storage
                .renew_user_account(&updated, &new.private_data)
                .map_err(|e| {
                    crate::telemetry::note_failure();
                    tracing::error!(error = %e, "новые ключи не сохранены");
                    "Не удалось сохранить изменения, попробуйте еще раз".to_string()
                })?;
            *record = updated;
            account.set_keys(Arc::new(chain));
            // Замок еще держится: иначе вор со старой сессией или старым паролем успел бы
            // испортить новые личные данные. Сначала пароль, потом сессии: открытая между ними
            // увидит, что пароль уже другой
            let replaced = self.gateway.auth_service().replace_credentials(
                self.tenant_id,
                &account.username,
                &new.password.record,
                &new.recovery.record,
            );
            self.sessions.revoke_user(&account.username);
            replaced
        };
        // Ошибка здесь не страшна: журнал дополнится, когда ключи впервые спросят
        let _ = self.log_keys(account);
        if let Err(e) = self.publish_to_directory(account) {
            tracing::warn!(error = %e, "новые ключи не попали в поиск");
        }
        is_active.map_err(|e| {
            crate::telemetry::note_failure();
            tracing::error!(error = %e, "новый пароль сохранен, но пока не действует");
            "Вход временно недоступен, попробуйте позже".to_string()
        })
    }
}

/// Собирает цепочку ключей из записи на диске.
pub fn saved_chain(
    record: &cryptox_proto::PersistedUserAccountProto,
) -> Result<Arc<KeyChain>, String> {
    let versions = record
        .previous_keys
        .iter()
        .chain(&record.public_key_bundle)
        .cloned()
        .collect();
    KeyChain::verify(&cryptox_proto::PublicKeyChainProto { versions })
        .map(Arc::new)
        .map_err(|e| e.to_string())
}

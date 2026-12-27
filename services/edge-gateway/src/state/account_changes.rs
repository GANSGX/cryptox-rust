//! Изменения аккаунта, при которых ключи остаются прежними: имя и пароль.

use super::{Account, GatewayState, NewPassword, onboarding::check_vault, save_failed};
use crate::{session_auth::SESSION_REQUIRED_MESSAGE, session_registry::SessionKey};
use auth_vault_svc::AuthVaultService;

impl GatewayState {
    /// Меняет имя, которое видят люди.
    pub fn rename(&self, account: &Account, display_name: String) -> Result<(), String> {
        let mut record = account.lock_record();
        let mut updated = record.clone();
        updated.display_name.clone_from(&display_name);
        self.storage
            .update_user_account(&updated)
            .map_err(|e| save_failed(&e))?;
        *record = updated;
        let directory = self.gateway.directory_service();
        if let Err(e) = directory.rename_entry(self.tenant_id, account.user_id, &display_name) {
            tracing::warn!(error = %e, "новое имя не попало в поиск");
        }
        account.set_display_name(display_name);
        Ok(())
    }

    /// Меняет пароль и завершает все остальные сессии. Старый пароль уже проверен. Ключи аккаунта
    /// прежние: новыми пришлось бы запереть и сейф ключа восстановления, а его здесь нет.
    pub fn replace_password(
        &self,
        account: &Account,
        session: &SessionKey,
        new: NewPassword,
    ) -> Result<(), String> {
        check_vault(&new.vault, account.keys().current())?;
        AuthVaultService::validate_record(&new.record)
            .map_err(|_| "Некорректные данные аккаунта".to_string())?;
        // Сброс по ключу восстановления завершает сессии под тем же замком: запрос вора, начатый
        // до сброса, остановит проверка сессии
        let mut record = account.lock_record();
        if self.sessions.resolve(session, Self::now_ms()).is_none() {
            return Err(SESSION_REQUIRED_MESSAGE.to_string());
        }
        let mut updated = record.clone();
        updated.password_record.clone_from(&new.record);
        updated.password_vault = Some(new.vault);
        self.storage
            .update_user_account(&updated)
            .map_err(|e| save_failed(&e))?;
        *record = updated;
        // Сначала пароль, потом сессии: открытая между ними увидит, что пароль уже другой
        let auth = self.gateway.auth_service();
        let replaced = auth.replace_password(self.tenant_id, &account.username, &new.record);
        self.sessions.revoke_others(&account.username, session);
        drop(record);
        replaced.map_err(|e| {
            crate::telemetry::note_failure();
            tracing::error!(error = %e, "новый пароль сохранен, но пока не действует");
            "Вход временно недоступен, попробуйте позже".to_string()
        })
    }
}

//! Загрузка аккаунтов с диска и их обновление.

use super::{Account, GatewayState, save_failed};
use cryptox_proto::{DeviceId, PersistedUserAccountProto, RegisterUserRequest};
use std::{collections::HashMap, sync::Arc};

impl GatewayState {
    /// Восстанавливает аккаунты. Нечитаемая база останавливает запуск: иначе сервер
    /// поднялся бы «пустым» и пользователи не нашли бы свои аккаунты.
    pub(super) fn load_accounts(&self) -> Result<(), String> {
        let saved = self
            .storage
            .load_all_user_accounts(self.tenant_id)
            .map_err(|e| format!("не удалось прочитать аккаунты, проверьте ключ базы: {e}"))?;
        for record in saved {
            let username = record.username.clone();
            self.restore_account(record)
                .map_err(|e| format!("аккаунт @{username} не восстановлен: {e}"))?;
        }
        self.load_chats()?;
        // Сервер мог остановиться между созданием аккаунта и записью в журнал
        let keys: Vec<_> = self
            .accounts
            .iter()
            .map(|account| account.keys().current().clone())
            .collect();
        self.key_log
            .publish(&keys, Self::now_ms())
            .map_err(|e| format!("журнал ключей не дополнен: {e}"))
    }

    fn restore_account(&self, record: PersistedUserAccountProto) -> Result<(), String> {
        self.gateway
            .auth_service()
            .register_user(&RegisterUserRequest {
                public_key_bundle: record.public_key_bundle.clone(),
                password_record: record.password_record.clone(),
                recovery_record: record.recovery_record.clone(),
            })
            .map_err(|e| e.to_string())?;
        if !record.email.is_empty() {
            self.email_to_username
                .insert(record.email.clone(), record.username.clone());
        }
        let account = self.activate_account(record)?;
        self.publish_to_directory(&account)
    }

    /// Делает сохраненный аккаунт доступным остальным.
    pub(super) fn activate_account(
        &self,
        record: PersistedUserAccountProto,
    ) -> Result<Arc<Account>, String> {
        let user_id =
            cryptox_proto::UserId::from_slice(&record.user_id).map_err(|e| e.to_string())?;
        let token = self
            .gateway
            .auth_service()
            .mint_session_token(self.tenant_id, user_id, DeviceId::new_v7(), Self::now_ms())
            .map_err(|e| e.to_string())?;
        let account = Arc::new(Account::new(record, token)?);
        self.accounts
            .insert(account.username.clone(), Arc::clone(&account));
        Ok(account)
    }

    /// Добавляет человека в поиск. Повторный вызов ничего не меняет.
    pub fn publish_to_directory(&self, account: &Account) -> Result<(), String> {
        let directory = self.gateway.directory_service();
        let token = account.active_token();
        let now_ms = Self::now_ms();
        let keys = account.keys();
        let is_published = directory
            .get_by_user_id(&token, account.user_id, now_ms)
            .is_ok_and(|entry| entry.public_key_bundle.as_ref() == Some(keys.current()));
        if is_published {
            return Ok(());
        }
        directory
            .publish_or_rotate_entry(
                &token,
                &account.username,
                &account.display_name,
                keys.current().clone(),
                now_ms,
            )
            .map(|_| ())
            .map_err(|e| e.to_string())
    }

    /// Запоминает переписку у обоих участников.
    pub fn remember_chat(&self, first: &Account, second: &Account) -> Result<(), String> {
        if first.has_partner(&second.username) && second.has_partner(&first.username) {
            return Ok(());
        }
        self.storage
            .put_chat(self.tenant_id, first.user_id, second.user_id)
            .map_err(|e| save_failed(&e))?;
        first.add_partner(&second.username);
        second.add_partner(&first.username);
        Ok(())
    }

    fn load_chats(&self) -> Result<(), String> {
        let chats = self
            .storage
            .load_all_chats(self.tenant_id)
            .map_err(|e| format!("не удалось прочитать списки чатов: {e}"))?;
        let by_id: HashMap<_, _> = self
            .accounts
            .iter()
            .map(|account| (account.user_id, Arc::clone(&account)))
            .collect();
        for (owner, partner) in chats {
            if let (Some(owner), Some(partner)) = (by_id.get(&owner), by_id.get(&partner)) {
                owner.add_partner(&partner.username);
            }
        }
        Ok(())
    }
}

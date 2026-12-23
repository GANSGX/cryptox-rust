//! Загрузка аккаунтов с диска и их обновление.

use super::{ClientDeviceEnclave, GatewayState};
use cryptox_core::{ChatSession, CloudKeyVault};
use cryptox_proto::{
    DeviceId, EncryptionPolicy, PersistedUserAccountProto, RegisterUserRequest, UserId,
};
use dashmap::DashMap;
use std::{
    collections::HashMap,
    sync::{
        Arc, RwLock,
        atomic::{AtomicU64, Ordering},
    },
};

impl GatewayState {
    /// Восстанавливает аккаунты. Нечитаемая база останавливает запуск: иначе сервер
    /// поднялся бы «пустым» и пользователи не нашли бы свои аккаунты.
    pub(super) fn load_accounts(&self) -> Result<(), String> {
        let Some(storage) = &self.disk_storage else {
            return Ok(());
        };
        let accounts = storage
            .load_all_user_accounts(self.tenant_id)
            .map_err(|e| format!("не удалось прочитать аккаунты, проверьте ключ базы: {e}"))?;

        let mut usernames: HashMap<UserId, String> = HashMap::with_capacity(accounts.len());
        let mut restored: Vec<(String, Vec<ChatSession>)> = Vec::new();
        for account in accounts {
            let username = account.username.clone();
            let (user_id, sessions) = self
                .restore_account(account)
                .map_err(|e| format!("аккаунт @{username} не восстановлен: {e}"))?;
            usernames.insert(user_id, username.clone());
            restored.push((username, sessions));
        }

        for (username, sessions) in restored {
            let Some(enclave) = self.enclave(&username) else {
                continue;
            };
            for session in sessions {
                if let Some(peer) = usernames.get(&session.peer_user_id()) {
                    enclave.sessions.insert(peer.clone(), session);
                    // Базы прежних версий не хранили список чатов, он восстанавливается по сессиям
                    self.remember_chat(&username, peer)?;
                }
            }
        }
        Ok(())
    }

    fn restore_account(
        &self,
        account: PersistedUserAccountProto,
    ) -> Result<(UserId, Vec<ChatSession>), String> {
        let missing = || "запись неполная".to_string();
        let user_id = UserId::from_slice(&account.user_id).map_err(|e| e.to_string())?;
        let bundle = account.public_key_bundle.clone().ok_or_else(missing)?;
        let password_vault = account.password_vault_blob.clone().ok_or_else(missing)?;
        let recovery_vault = account.recovery_vault_blob.clone().ok_or_else(missing)?;
        let device_id = DeviceId::from_slice(&bundle.device_id).map_err(|e| e.to_string())?;

        let (identity, sessions) = CloudKeyVault::unlock_from_cloud_blob(
            &recovery_vault,
            account.recovery_key.as_bytes(),
            device_id,
            EncryptionPolicy::StrictZeroKnowledge,
            None,
        )
        .map_err(|e| e.to_string())?;

        let auth = self.gateway.auth_service();
        let vault_version = password_vault.vault_version;
        auth.restore_registered_user(RegisterUserRequest {
            tenant_id: account.tenant_id.clone(),
            user_id: account.user_id.clone(),
            username: account.username.clone(),
            auth_verifying_key: account.auth_verifying_key.clone(),
            public_key_bundle: Some(bundle.clone()),
            initial_vault_blob: Some(password_vault),
        })
        .map_err(|e| e.to_string())?;

        let now_ms = Self::now_ms();
        let token = auth
            .mint_restored_session_token(self.tenant_id, user_id, device_id, now_ms)
            .map_err(|e| e.to_string())?;
        self.gateway
            .directory_service()
            .publish_or_rotate_entry(
                &token,
                &account.username,
                &account.display_name,
                bundle,
                now_ms + 1,
            )
            .map_err(|e| e.to_string())?;

        if !account.email.is_empty() {
            self.email_to_username
                .insert(account.email.clone(), account.username.clone());
        }
        self.client_enclaves.insert(
            account.username.clone(),
            Arc::new(ClientDeviceEnclave {
                username: account.username.clone(),
                display_name: account.display_name.clone(),
                identity,
                service_token: RwLock::new(token),
                device_number: 1,
                vault_version: AtomicU64::new(vault_version),
                recovery_key: account.recovery_key.clone(),
                recovery_vault_blob: recovery_vault,
                sessions: DashMap::new(),
            }),
        );
        self.persisted_accounts
            .insert(account.username.clone(), account);
        Ok((user_id, sessions))
    }

    /// Меняет запись аккаунта и сразу сохраняет ее. Блокировка записи держится до конца,
    /// чтобы более старая версия не легла на диск поверх новой.
    pub fn update_account(
        &self,
        username: &str,
        change: impl FnOnce(&mut PersistedUserAccountProto),
    ) -> Result<(), String> {
        let mut account = self
            .persisted_accounts
            .get_mut(username)
            .ok_or("Аккаунт не найден")?;
        let mut updated = account.clone();
        change(&mut updated);
        if let Some(storage) = &self.disk_storage {
            storage.put_user_account(&updated).map_err(|e| {
                tracing::error!(error = %e, "не удалось сохранить аккаунт");
                "Не удалось сохранить изменения, попробуйте еще раз".to_string()
            })?;
        }
        *account = updated;
        Ok(())
    }

    /// Сохраняет сессии чатов в резервном сейфе аккаунта.
    pub fn save_chat_sessions(&self, enclave: &ClientDeviceEnclave) -> Result<(), String> {
        let blob = {
            let guards: Vec<_> = enclave.sessions.iter().collect();
            let sessions: Vec<&ChatSession> = guards.iter().map(|g| g.value()).collect();
            CloudKeyVault::seal_to_cloud_blob(
                &enclave.identity,
                &sessions,
                enclave.recovery_key.as_bytes(),
                enclave.vault_version.load(Ordering::Relaxed).max(1),
                Self::recovery_key_profile(),
            )
            .map_err(|e| e.to_string())?
        };
        self.update_account(&enclave.username, |acc| {
            acc.recovery_vault_blob = Some(blob);
        })
    }

    /// Запоминает переписку у обоих участников.
    pub fn remember_chat(&self, first: &str, second: &str) -> Result<(), String> {
        for (owner, partner) in [(first, second), (second, first)] {
            let known = self
                .persisted_accounts
                .get(owner)
                .is_some_and(|acc| acc.chat_partners.iter().any(|p| p == partner));
            if !known {
                self.update_account(owner, |acc| {
                    if !acc.chat_partners.iter().any(|p| p == partner) {
                        acc.chat_partners.push(partner.to_string());
                    }
                })?;
            }
        }
        Ok(())
    }
}

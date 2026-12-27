//! Аккаунт в памяти сервера. Закрытых ключей здесь нет, они есть только у владельца.

use super::{GatewayState, account_keys::saved_chain};
use cryptox_e2ee::KeyChain;
use cryptox_proto::{DeviceId, PersistedUserAccountProto, SignedSessionToken, UserId};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{Arc, Mutex, MutexGuard, PoisonError, RwLock},
};

/// Внутренний токен сервисов продлевается, когда до его истечения остается меньше часа.
const SERVICE_TOKEN_REFRESH_MARGIN_MS: u64 = 60 * 60 * 1000;

pub struct Account {
    pub username: String,
    /// Имя, которое видят люди. Читать через `display_name()`.
    display_name: RwLock<String>,
    pub user_id: UserId,
    /// Открытые ключи всех версий. Читать через `keys()`.
    keys: RwLock<Arc<KeyChain>>,
    /// Внутренний 24-часовой токен. Читать через `active_token()`.
    service_token: RwLock<SignedSessionToken>,
    /// Люди, с которыми есть переписка, и писал ли им владелец сам.
    partners: RwLock<BTreeMap<String, bool>>,
    /// Новые собеседники, первое сообщение которым еще записывается.
    starting: Mutex<BTreeSet<String>>,
    /// То же, что лежит на диске. Меняется вместе с диском, методами `GatewayState`.
    record: Mutex<PersistedUserAccountProto>,
}

impl Account {
    pub(super) fn new(
        record: PersistedUserAccountProto,
        token: SignedSessionToken,
    ) -> Result<Self, String> {
        Ok(Self {
            username: record.username.clone(),
            display_name: RwLock::new(record.display_name.clone()),
            user_id: UserId::from_slice(&record.user_id).map_err(|e| e.to_string())?,
            keys: RwLock::new(saved_chain(&record)?),
            service_token: RwLock::new(token),
            partners: RwLock::default(),
            starting: Mutex::default(),
            record: Mutex::new(record),
        })
    }

    #[must_use]
    pub fn display_name(&self) -> String {
        let name = self.display_name.read();
        name.unwrap_or_else(PoisonError::into_inner).clone()
    }

    pub(super) fn set_display_name(&self, name: String) {
        let current = self.display_name.write();
        *current.unwrap_or_else(PoisonError::into_inner) = name;
    }

    #[must_use]
    pub fn keys(&self) -> Arc<KeyChain> {
        Arc::clone(&self.keys.read().unwrap_or_else(PoisonError::into_inner))
    }

    pub(super) fn set_keys(&self, keys: Arc<KeyChain>) {
        *self.keys.write().unwrap_or_else(PoisonError::into_inner) = keys;
    }

    pub(super) fn lock_record(&self) -> MutexGuard<'_, PersistedUserAccountProto> {
        self.record.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Читает запись аккаунта. Внутри нельзя обращаться к ней повторно.
    pub fn read<T>(&self, f: impl FnOnce(&PersistedUserAccountProto) -> T) -> T {
        f(&self.lock_record())
    }

    /// Люди, с которыми у пользователя есть переписка.
    #[must_use]
    pub fn chat_partners(&self) -> Vec<String> {
        let partners = self.partners.read().unwrap_or_else(PoisonError::into_inner);
        partners.keys().cloned().collect()
    }

    #[must_use]
    pub fn has_partner(&self, username: &str) -> bool {
        let partners = self.partners.read().unwrap_or_else(PoisonError::into_inner);
        partners.contains_key(username)
    }

    /// Писал ли владелец этому человеку сам.
    #[must_use]
    pub fn has_written_to(&self, username: &str) -> bool {
        let partners = self.partners.read().unwrap_or_else(PoisonError::into_inner);
        partners.get(username).copied().unwrap_or_default()
    }

    pub(super) fn add_partner(&self, username: &str, has_written: bool) {
        let mut partners = self
            .partners
            .write()
            .unwrap_or_else(PoisonError::into_inner);
        *partners.entry(username.to_string()).or_default() |= has_written;
        drop(partners);
        self.lock_starting().remove(username);
    }

    fn lock_starting(&self) -> MutexGuard<'_, BTreeSet<String>> {
        self.starting.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Можно ли писать этому человеку. `allow` спрашивают один раз на нового собеседника, даже
    /// если первые сообщения ему пришли одновременно.
    pub fn may_write_to(&self, username: &str, allow: impl FnOnce() -> bool) -> bool {
        if self.has_partner(username) {
            return true;
        }
        let mut starting = self.lock_starting();
        // Пока ждали очереди, первое сообщение могло уже записаться
        if starting.contains(username) || self.has_partner(username) {
            return true;
        }
        let is_allowed = allow();
        if is_allowed {
            starting.insert(username.to_string());
        }
        is_allowed
    }

    /// Текущий внутренний токен для вызовов сервисов.
    #[must_use]
    pub fn active_token(&self) -> SignedSessionToken {
        self.service_token
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

impl GatewayState {
    /// Продлевает 24-часовой внутренний токен, иначе через сутки работы сервера чаты
    /// перестают открываться.
    pub fn refresh_service_token(&self, username: &str, now_ms: u64) {
        let Some(account) = self.account(username) else {
            return;
        };
        let deadline = now_ms.saturating_add(SERVICE_TOKEN_REFRESH_MARGIN_MS);
        if account.active_token().expires_at_ms > deadline {
            return;
        }
        if let Ok(token) = self.gateway.auth_service().mint_session_token(
            self.tenant_id,
            account.user_id,
            DeviceId::new_v7(),
            now_ms,
        ) {
            *account
                .service_token
                .write()
                .unwrap_or_else(PoisonError::into_inner) = token;
        }
    }
}

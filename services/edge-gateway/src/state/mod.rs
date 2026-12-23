//! Состояние шлюза: аккаунты, сессии, присутствие и доступ к хранилищу.

mod account;
mod account_store;
mod history_store;
mod onboarding;

pub use account::Account;
pub use history_store::{MAX_HISTORY_PAGE, read_failed, save_failed};
pub use onboarding::{NewAccount, NewPassword};

use crate::{
    EdgeGateway, event_hub::EventHub, rate_limit::AttemptLimiter, session_registry::SessionRegistry,
};
use cryptox_proto::TenantId;
use cryptox_storage::{EncryptedStorageEngine, SecretName};
use dashmap::DashMap;
use std::{
    path::PathBuf,
    sync::{Arc, atomic::AtomicBool},
    time::{SystemTime, UNIX_EPOCH},
};

const L1_CACHE_ENTRIES: usize = 100_000;
const OPAQUE_SECRET: SecretName = *b"opaque-setup-v1 ";

/// Идентификатор организации этого сервера. Менять нельзя: по нему открываются записи на диске.
const TENANT_ID: [u8; 16] = [
    0x01, 0x90, 0x00, 0x00, 0x00, 0x00, 0x70, 0x00, 0x80, 0x00, 0x63, 0x72, 0x79, 0x70, 0x74, 0x6f,
];

/// Файл базы и ключ ее шифрования.
pub struct StorageOptions {
    pub path: PathBuf,
    pub root_key: [u8; 32],
}

pub struct StateOptions {
    pub storage: StorageOptions,
    /// Маршруты имитации сбоев.
    pub diagnostics: bool,
    /// Попыток входа, регистрации и восстановления в минуту с одного адреса.
    pub auth_attempts_per_minute: u32,
    /// Брать адрес клиента из `X-Forwarded-For`. Включать только за своим прокси.
    pub trust_proxy: bool,
}

impl StateOptions {
    #[must_use]
    pub const fn new(storage: StorageOptions) -> Self {
        Self {
            storage,
            diagnostics: false,
            auth_attempts_per_minute: 60,
            trust_proxy: false,
        }
    }
}

pub struct GatewayState {
    pub tenant_id: TenantId,
    pub gateway: Arc<EdgeGateway>,
    pub storage: Arc<EncryptedStorageEngine>,
    pub accounts: DashMap<String, Arc<Account>>,
    pub email_to_username: DashMap<String, String>,
    /// Открытые WebSocket-соединения по пользователям.
    pub active_ws_connections: DashMap<String, usize>,
    pub last_seen_by_username: DashMap<String, u64>,
    pub events: EventHub,
    pub sessions: SessionRegistry,
    /// Загрузки медиа, еще не приложенные к сообщению.
    pub pending_uploads: DashMap<[u8; 16], PendingUpload>,
    /// Разрешения задать новый пароль после входа по ключу восстановления.
    pub reset_tickets: DashMap<[u8; 32], ResetTicket>,
    pub auth_limiter: AttemptLimiter,
    pub diagnostics: bool,
    pub trust_proxy: bool,
    pub auth_down: AtomicBool,
    pub directory_down: AtomicBool,
    pub presence_down: AtomicBool,
}

pub struct PendingUpload {
    pub owner: String,
    pub started_ms: u64,
}

pub struct ResetTicket {
    pub username: String,
    pub expires_at_ms: u64,
}

impl GatewayState {
    pub fn new(gateway: Arc<EdgeGateway>, options: StateOptions) -> Result<Arc<Self>, String> {
        let tenant_id = TenantId::from_slice(&TENANT_ID).map_err(|e| e.to_string())?;
        let StorageOptions { path, root_key } = options.storage;
        let storage = EncryptedStorageEngine::open_or_create(path, root_key, L1_CACHE_ENTRIES)
            .map(Arc::new)
            .map_err(|e| e.to_string())?;
        gateway.messaging_service().keep_history_elsewhere();
        let sessions = SessionRegistry::open(tenant_id, Arc::clone(&storage), Self::now_ms())?;

        let state = Arc::new(Self {
            tenant_id,
            gateway,
            storage,
            accounts: DashMap::new(),
            email_to_username: DashMap::new(),
            active_ws_connections: DashMap::new(),
            last_seen_by_username: DashMap::new(),
            events: EventHub::default(),
            sessions,
            pending_uploads: DashMap::new(),
            reset_tickets: DashMap::new(),
            auth_limiter: AttemptLimiter::per_minute(options.auth_attempts_per_minute),
            diagnostics: options.diagnostics,
            trust_proxy: options.trust_proxy,
            auth_down: AtomicBool::new(false),
            directory_down: AtomicBool::new(false),
            presence_down: AtomicBool::new(false),
        });
        state.load_login_secret()?;
        state.load_accounts()?;
        Ok(state)
    }

    /// Секрет входа общий для всех аккаунтов: с новым не подойдет ни один пароль.
    fn load_login_secret(&self) -> Result<(), String> {
        let auth = self.gateway.auth_service();
        let failed = |e: &dyn std::fmt::Display| {
            format!("не удалось прочитать секрет входа, проверьте ключ базы: {e}")
        };
        match self
            .storage
            .get_server_secret(self.tenant_id, OPAQUE_SECRET)
            .map_err(|e| failed(&e))?
        {
            Some(saved) => auth.restore_opaque_setup(&saved).map_err(|e| failed(&e)),
            None => self
                .storage
                .put_server_secret(self.tenant_id, OPAQUE_SECRET, &auth.export_opaque_setup())
                .map_err(|e| failed(&e)),
        }
    }

    #[must_use]
    pub fn now_ms() -> u64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(1_700_000_000_000)
    }

    #[must_use]
    pub fn account(&self, username: &str) -> Option<Arc<Account>> {
        self.accounts.get(username).map(|r| Arc::clone(&*r))
    }

    /// Приводит логин или почту к имени пользователя.
    #[must_use]
    pub fn resolve_identifier(&self, raw: &str) -> String {
        let trimmed = raw.trim().to_ascii_lowercase();
        if let Some(mapped) = self.email_to_username.get(&trimmed) {
            return mapped.value().clone();
        }
        trimmed.trim_start_matches('@').to_string()
    }

    /// `(в сети, время последней активности)`.
    #[must_use]
    pub fn get_peer_presence(&self, account: &Account) -> (bool, u64) {
        let is_online = self
            .active_ws_connections
            .get(&account.username)
            .is_some_and(|c| *c.value() > 0);
        let local = self
            .last_seen_by_username
            .get(&account.username)
            .map_or(0, |r| *r.value());
        let remote = self
            .gateway
            .presence_service()
            .get_last_seen_ms(self.tenant_id, account.user_id);
        (is_online, local.max(remote.unwrap_or(0)))
    }

    /// Сообщает о входе и выходе только собеседникам, а не всем пользователям сервера.
    pub fn publish_presence(&self, username: &str, status: &str) {
        let partners = self
            .account(username)
            .map(|account| account.chat_partners())
            .unwrap_or_default();
        for partner in partners {
            self.events
                .publish_to(&[&partner], "presence_changed", username, status, 0);
        }
    }

    pub fn purge_expired(&self, now_ms: u64) {
        self.sessions.purge_expired(now_ms);
        self.gateway.auth_service().prune_expired(now_ms);
        self.reset_tickets
            .retain(|_, ticket| now_ms < ticket.expires_at_ms);
    }
}

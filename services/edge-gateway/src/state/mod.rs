//! Состояние шлюза: аккаунты, сессии, присутствие и доступ к хранилищу.

mod account_store;
mod history_store;
mod onboarding;

pub use history_store::MAX_HISTORY_PAGE;
pub use onboarding::NewAccount;

use crate::{
    EdgeGateway, event_hub::EventHub, rate_limit::AttemptLimiter, session_registry::SessionRegistry,
};
use cryptox_core::{Argon2Profile, ChatSession, UserIdentity};
use cryptox_proto::{EncryptedVaultBlob, PersistedUserAccountProto, SignedSessionToken, TenantId};
use cryptox_storage::EncryptedStorageEngine;
use dashmap::DashMap;
use std::{
    path::PathBuf,
    sync::{
        Arc, RwLock,
        atomic::{AtomicBool, AtomicU64},
    },
    time::{SystemTime, UNIX_EPOCH},
};
use tokio::sync::Semaphore;

/// Одновременных вычислений `Argon2id`: каждое занимает 64 МиБ, поэтому их число ограничено.
const MAX_PARALLEL_PASSWORD_HASHES: usize = 4;
const L1_CACHE_ENTRIES: usize = 100_000;

/// Идентификатор организации этого сервера. Менять нельзя: по нему открываются записи на диске.
const TENANT_ID: [u8; 16] = [
    0x01, 0x90, 0x00, 0x00, 0x00, 0x00, 0x70, 0x00, 0x80, 0x00, 0x63, 0x72, 0x79, 0x70, 0x74, 0x6f,
];

/// Ключи и сессии чатов одного аккаунта в памяти сервера.
pub struct ClientDeviceEnclave {
    pub username: String,
    pub display_name: String,
    pub identity: UserIdentity,
    /// Внутренний 24-часовой токен. Читать через `active_token()`, продлевает `refresh_service_token`.
    pub service_token: RwLock<SignedSessionToken>,
    pub device_number: u32,
    pub vault_version: AtomicU64,
    pub recovery_key: String,
    pub recovery_vault_blob: EncryptedVaultBlob,
    pub sessions: DashMap<String, ChatSession>,
}

/// Файл базы и ключ ее шифрования.
pub struct StorageOptions {
    pub path: PathBuf,
    pub root_key: [u8; 32],
}

pub struct StateOptions {
    /// `None`: только память, для тестов.
    pub storage: Option<StorageOptions>,
    /// Демонстрационные аккаунты с общеизвестным паролем. Только для разработки.
    pub demo_accounts: bool,
    /// Маршруты имитации сбоев.
    pub diagnostics: bool,
    pub password_profile: Argon2Profile,
    /// Попыток входа, регистрации и восстановления в минуту с одного адреса.
    pub auth_attempts_per_minute: u32,
    /// Брать адрес клиента из `X-Forwarded-For`. Включать только за своим прокси.
    pub trust_proxy: bool,
    /// Операции сквозного шифрования. Чат на них еще не переведен.
    pub e2ee_preview: bool,
}

impl Default for StateOptions {
    fn default() -> Self {
        Self {
            storage: None,
            demo_accounts: false,
            diagnostics: false,
            password_profile: Argon2Profile::production_owasp_l3(),
            auth_attempts_per_minute: 60,
            trust_proxy: false,
            e2ee_preview: false,
        }
    }
}

pub struct GatewayState {
    pub tenant_id: TenantId,
    pub gateway: Arc<EdgeGateway>,
    pub disk_storage: Option<Arc<EncryptedStorageEngine>>,
    pub client_enclaves: DashMap<String, Arc<ClientDeviceEnclave>>,
    pub email_to_username: DashMap<String, String>,
    pub persisted_accounts: DashMap<String, PersistedUserAccountProto>,
    /// Фрагменты медиа при работе без диска.
    pub ram_voice_chunks: DashMap<([u8; 16], u32), Vec<u8>>,
    /// Открытые WebSocket-соединения по пользователям.
    pub active_ws_connections: DashMap<String, usize>,
    pub last_seen_by_username: DashMap<String, u64>,
    pub events: EventHub,
    pub sessions: SessionRegistry,
    /// Загрузки медиа, еще не приложенные к сообщению.
    pub pending_uploads: DashMap<[u8; 16], PendingUpload>,
    pub auth_limiter: AttemptLimiter,
    pub password_slots: Arc<Semaphore>,
    pub password_profile: Argon2Profile,
    pub diagnostics: bool,
    pub trust_proxy: bool,
    pub e2ee_preview: bool,
    pub auth_down: AtomicBool,
    pub directory_down: AtomicBool,
    pub presence_down: AtomicBool,
}

pub struct PendingUpload {
    pub owner: String,
    pub started_ms: u64,
}

impl GatewayState {
    pub fn new(gateway: Arc<EdgeGateway>, options: StateOptions) -> Result<Arc<Self>, String> {
        let tenant_id = TenantId::from_slice(&TENANT_ID).map_err(|e| e.to_string())?;
        let disk_storage = options
            .storage
            .map(|s| EncryptedStorageEngine::open_or_create(s.path, s.root_key, L1_CACHE_ENTRIES))
            .transpose()
            .map_err(|e| e.to_string())?
            .map(Arc::new);
        if disk_storage.is_some() {
            // Полная история лежит на диске, в памяти достаточно свежих сообщений
            gateway.messaging_service().enable_bounded_cache();
        }
        let sessions = SessionRegistry::open(tenant_id, disk_storage.clone(), Self::now_ms())?;

        let state = Arc::new(Self {
            tenant_id,
            gateway,
            disk_storage,
            client_enclaves: DashMap::new(),
            email_to_username: DashMap::new(),
            persisted_accounts: DashMap::new(),
            ram_voice_chunks: DashMap::new(),
            active_ws_connections: DashMap::new(),
            last_seen_by_username: DashMap::new(),
            events: EventHub::default(),
            sessions,
            pending_uploads: DashMap::new(),
            auth_limiter: AttemptLimiter::per_minute(options.auth_attempts_per_minute),
            password_slots: Arc::new(Semaphore::new(MAX_PARALLEL_PASSWORD_HASHES)),
            password_profile: options.password_profile,
            diagnostics: options.diagnostics,
            trust_proxy: options.trust_proxy,
            e2ee_preview: options.e2ee_preview,
            auth_down: AtomicBool::new(false),
            directory_down: AtomicBool::new(false),
            presence_down: AtomicBool::new(false),
        });
        state.load_accounts()?;
        if options.demo_accounts {
            state.create_demo_accounts()?;
        }
        Ok(state)
    }

    #[must_use]
    pub fn now_ms() -> u64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(1_700_000_000_000)
    }

    #[must_use]
    pub fn enclave(&self, username: &str) -> Option<Arc<ClientDeviceEnclave>> {
        self.client_enclaves.get(username).map(|r| Arc::clone(&*r))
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
    pub fn get_peer_presence(&self, username: &str) -> (bool, u64) {
        let is_online = self
            .active_ws_connections
            .get(username)
            .is_some_and(|c| *c.value() > 0);
        let local = self
            .last_seen_by_username
            .get(username)
            .map_or(0, |r| *r.value());
        let remote = self.enclave(username).and_then(|enclave| {
            self.gateway
                .presence_service()
                .get_last_seen_ms(self.tenant_id, enclave.identity.user_id())
        });
        (is_online, local.max(remote.unwrap_or(0)))
    }

    /// Люди, с которыми у пользователя есть переписка.
    #[must_use]
    pub fn chat_partners(&self, username: &str) -> Vec<String> {
        self.persisted_accounts
            .get(username)
            .map(|acc| acc.chat_partners.clone())
            .unwrap_or_default()
    }

    /// Сообщает о входе и выходе только собеседникам, а не всем пользователям сервера.
    pub fn publish_presence(&self, username: &str, status: &str) {
        for partner in self.chat_partners(username) {
            self.events
                .publish_to(&[&partner], "presence_changed", username, status, 0);
        }
    }
}

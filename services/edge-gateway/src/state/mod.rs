//! Состояние шлюза: аккаунты, сессии, присутствие и доступ к хранилищу.

mod account;
mod account_changes;
mod account_keys;
mod account_store;
mod history_store;
mod media_ledger;
mod onboarding;
mod server_secrets;

pub use account::Account;
pub use account_keys::AccountRecovery;
pub use history_store::{MAX_HISTORY_PAGE, read_failed, save_failed};
pub use onboarding::{NewAccount, NewPassword};

use crate::{
    EdgeGateway,
    backups::{BackupOptions, Backups},
    device_cookie::DeviceMarks,
    disk_space::DiskSpace,
    event_hub::EventHub,
    limits::Limits,
    places::Places,
    secrets::ServerSecrets,
    session_registry::SessionRegistry,
    telemetry::Operations,
};
use cryptox_proto::TenantId;
use cryptox_storage::{DiskTraffic, EncryptedStorageEngine, SecretName, compact_database};
use dashmap::DashMap;
use embedded_page::OwnHosts;
use key_log_svc::{KeyLog, KeyLogKeys};
use media_ledger::MediaLedger;
use server_secrets::ServerSecretStore;
use std::{
    path::PathBuf,
    sync::Arc,
    time::{SystemTime, UNIX_EPOCH},
};
use tokio::sync::Semaphore;

const L1_CACHE_ENTRIES: usize = 100_000;
const DEFAULT_USER_STORAGE_BYTES: u64 = 5 * 1024 * 1024 * 1024;
/// Обычной переписки на это место хватает на миллионы сообщений.
const DEFAULT_USER_MESSAGES_BYTES: u64 = 1024 * 1024 * 1024;
const DEFAULT_MIN_FREE_BYTES: u64 = 1024 * 1024 * 1024;
const MAX_LOG_AUDITS: usize = 2;
const OPAQUE_SECRET: SecretName = *b"opaque-setup-v1 ";
const DEVICE_SECRET: SecretName = *b"device-cookie-v1";
const LOG_SIGNING_SECRET: SecretName = *b"keylog-sign-v1  ";
const LOG_VRF_SECRET: SecretName = *b"keylog-vrf-v1   ";

/// Идентификатор организации этого сервера. Менять нельзя: по нему открываются записи на диске.
const TENANT_ID: [u8; 16] = [
    0x01, 0x90, 0x00, 0x00, 0x00, 0x00, 0x70, 0x00, 0x80, 0x00, 0x63, 0x72, 0x79, 0x70, 0x74, 0x6f,
];

pub fn tenant_id() -> Result<TenantId, String> {
    TenantId::from_slice(&TENANT_ID).map_err(|e| e.to_string())
}

/// Файл базы и ключи, которые хранятся отдельно от него.
pub struct StorageOptions {
    pub path: PathBuf,
    pub secrets: ServerSecrets,
}

pub struct StateOptions {
    pub storage: StorageOptions,
    /// Маршруты имитации сбоев.
    pub diagnostics: bool,
    /// Под какими именами открывается внутренний адрес.
    pub admin_hosts: OwnHosts,
    /// Попыток входа, регистрации и восстановления в минуту с одного адреса.
    pub auth_attempts_per_minute: u32,
    /// Сколько места под файлы получает один человек.
    pub user_storage_bytes: u64,
    /// Сколько места получают его сообщения.
    pub user_messages_bytes: u64,
    /// Когда на диске остается меньше, сервер не принимает новое.
    pub min_free_bytes: u64,
    /// Новых аккаунтов в час с одного адреса.
    pub registrations_per_hour: u32,
    pub backups: Option<BackupOptions>,
    /// Брать адрес клиента из `X-Forwarded-For`. Включать только за своим прокси.
    pub trust_proxy: bool,
    /// Базы, по которым адрес превращается в место.
    pub places: Places,
}

impl StateOptions {
    #[must_use]
    pub fn new(storage: StorageOptions) -> Self {
        Self {
            storage,
            diagnostics: false,
            admin_hosts: OwnHosts::default(),
            auth_attempts_per_minute: 60,
            user_storage_bytes: DEFAULT_USER_STORAGE_BYTES,
            user_messages_bytes: DEFAULT_USER_MESSAGES_BYTES,
            min_free_bytes: DEFAULT_MIN_FREE_BYTES,
            registrations_per_hour: 30,
            backups: None,
            trust_proxy: false,
            places: Places::default(),
        }
    }
}

pub struct GatewayState {
    pub tenant_id: TenantId,
    pub gateway: Arc<EdgeGateway>,
    pub storage: Arc<EncryptedStorageEngine>,
    /// Открытый журнал ключей: по нему приложения проверяют честность сервера.
    pub key_log: KeyLog,
    pub accounts: DashMap<String, Arc<Account>>,
    pub email_to_username: DashMap<String, String>,
    /// Открытые WebSocket-соединения по пользователям.
    pub active_ws_connections: DashMap<String, usize>,
    pub last_seen_by_username: DashMap<String, u64>,
    pub events: EventHub,
    pub sessions: SessionRegistry,
    pub device_marks: DeviceMarks,
    /// Место, занятое файлами.
    pub media: MediaLedger,
    pub user_messages_bytes: u64,
    pub disk: DiskSpace,
    pub backups: Option<Arc<Backups>>,
    /// Разрешения задать новый пароль после входа по ключу восстановления.
    pub reset_tickets: DashMap<[u8; 32], ResetTicket>,
    pub limits: Limits,
    /// Сколько длятся операции и чем кончаются.
    pub operations: Operations,
    pub started_ms: u64,
    /// Сколько публичных проверок журнала считается одновременно: каждая занимает процессор.
    pub log_audits: Semaphore,
    pub diagnostics: bool,
    pub admin_hosts: OwnHosts,
    pub trust_proxy: bool,
    pub places: Places,
}

pub struct ResetTicket {
    pub username: String,
    pub expires_at_ms: u64,
}

impl GatewayState {
    pub fn new(gateway: Arc<EdgeGateway>, options: StateOptions) -> Result<Arc<Self>, String> {
        let tenant_id = tenant_id()?;
        let StorageOptions { path, secrets } = options.storage;
        let disk = DiskSpace::new(path.clone(), options.min_free_bytes);
        if path.exists() && disk.is_low(DiskTraffic::default()) {
            tracing::warn!("места на диске мало, база сжимается");
            if let Err(e) = compact_database(&path) {
                tracing::error!(error = %e, "база не сжата");
            }
        }
        let storage =
            EncryptedStorageEngine::open_or_create(path, &secrets.storage_key, L1_CACHE_ENTRIES)
                .map(Arc::new)
                .map_err(|e| e.to_string())?;
        gateway.messaging_service().keep_history_elsewhere();
        let sessions = SessionRegistry::open(tenant_id, Arc::clone(&storage), Self::now_ms())?;

        let secrets = ServerSecretStore {
            storage: Arc::clone(&storage),
            tenant_id,
            service_key: secrets.service_key,
        };
        // Секрет входа общий для всех аккаунтов: с новым не подойдет ни один пароль
        let auth = gateway.auth_service();
        let setup = secrets.load_or_create(OPAQUE_SECRET, || auth.export_opaque_setup().into())?;
        auth.restore_opaque_setup(&setup)
            .map_err(|e| e.to_string())?;
        // С новым ключом все устройства стали бы незнакомыми
        let device_marks = DeviceMarks::new(secrets.key(DEVICE_SECRET)?);
        let log_keys = KeyLogKeys {
            signing: secrets.key(LOG_SIGNING_SECRET)?,
            vrf: secrets.key(LOG_VRF_SECRET)?,
        };
        let key_log = KeyLog::open(Arc::clone(&storage), tenant_id, log_keys, Self::now_ms())
            .map_err(|e| format!("журнал ключей не открыт: {e}"))?;
        let saved_media = storage
            .load_all_media(tenant_id)
            .map_err(|e| format!("не удалось прочитать список файлов: {e}"))?;
        let media = MediaLedger::new(options.user_storage_bytes, saved_media);
        let backups = options.backups.map(Backups::open).transpose()?;
        if let Some((backups, restored_at)) = backups.as_ref().zip(key_log.restored_at()) {
            // Время восстановления бывает записано на будущее
            backups.note_restore(restored_at.min(Self::now_ms()));
        }
        let state = Arc::new(Self {
            tenant_id,
            gateway,
            storage,
            key_log,
            accounts: DashMap::new(),
            email_to_username: DashMap::new(),
            active_ws_connections: DashMap::new(),
            last_seen_by_username: DashMap::new(),
            events: EventHub::default(),
            sessions,
            device_marks,
            media,
            user_messages_bytes: options.user_messages_bytes,
            disk,
            backups: backups.map(Arc::new),
            reset_tickets: DashMap::new(),
            log_audits: Semaphore::new(MAX_LOG_AUDITS),
            limits: Limits::new(
                options.auth_attempts_per_minute,
                options.registrations_per_hour,
            ),
            operations: Operations::default(),
            started_ms: Self::now_ms(),
            diagnostics: options.diagnostics,
            admin_hosts: options.admin_hosts,
            trust_proxy: options.trust_proxy,
            places: options.places,
        });
        state.load_accounts()?;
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
    pub fn account(&self, username: &str) -> Option<Arc<Account>> {
        self.accounts.get(username).map(|r| Arc::clone(&*r))
    }

    /// Имя собеседника из запроса. Почта здесь не подходит: иначе по ней можно было бы узнать,
    /// чей это аккаунт.
    #[must_use]
    pub fn peer(&self, raw: &str) -> Option<Arc<Account>> {
        let name = raw.trim().trim_start_matches('@').to_ascii_lowercase();
        self.account(&name)
    }

    /// Приводит логин или почту к имени пользователя. Только для входа.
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
        self.sessions.save_activity(now_ms);
        self.sessions.purge_expired(now_ms);
        self.limits.forget_idle(now_ms);
        self.gateway.auth_service().prune_expired(now_ms);
        self.reset_tickets
            .retain(|_, ticket| now_ms < ticket.expires_at_ms);
    }
}

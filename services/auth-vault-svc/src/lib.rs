//! `auth-vault-svc`: вход по протоколу `OPAQUE` и внутренние токены сервисов.
//!
//! 1. Пароль и ключ восстановления на сервер не приходят. Он хранит запись `OPAQUE`, по которой
//!    нельзя войти и нельзя узнать пароль без перебора.
//! 2. Неизвестный пользователь получает такой же ответ, как известный с неверным паролем.
//! 3. Токены проверяет `AutonomousTokenVerifier` по открытому ключу, без обращения к этому
//!    сервису: если он недоступен, открытые чаты продолжают работать.

mod accounts;
mod error;
mod login;
mod token_verifier;
mod tokens;

pub use error::AuthVaultError;
pub use login::{FinishedLogin, LOGIN_ID_LEN, StartedLogin};
pub use token_verifier::{AutonomousTokenVerifier, VerifiedSessionClaims};

use cryptox_e2ee::password::OpaqueSuite;
use cryptox_proto::{TenantId, UserId};
use dashmap::DashMap;
use ed25519_dalek::SigningKey;
use opaque_ke::ServerSetup;
use rand_core::OsRng;
use std::sync::{
    Arc, PoisonError, RwLock,
    atomic::{AtomicBool, Ordering},
};

/// Между началом и концом входа устройство считает `Argon2id`, на слабом телефоне это секунды.
pub const LOGIN_TTL_MS: u64 = 60_000;
pub const DEFAULT_SESSION_TOKEN_TTL_MS: u64 = 24 * 60 * 60 * 1000;
/// Предел незавершенных входов в памяти.
pub const MAX_PENDING_LOGINS: usize = 32_768;
pub const MAX_VERIFIED_TOKEN_CACHE_ENTRIES: usize = 131_072;
/// Столько попыток без успеха разрешено за `ATTEMPT_WINDOW_MS`.
pub const MAX_FAILED_LOGIN_ATTEMPTS: u32 = 5;
pub const ATTEMPT_WINDOW_MS: u64 = 300_000;
pub const ACCOUNT_LOCKOUT_DURATION_MS: u64 = 300_000;

struct StoredCredentials {
    user_id: UserId,
    password_record: Vec<u8>,
    recovery_record: Vec<u8>,
}

pub struct AuthVaultService {
    issuer_signing_key: SigningKey,
    opaque: RwLock<Arc<ServerSetup<OpaqueSuite>>>,
    accounts: DashMap<(TenantId, String), StoredCredentials>,
    user_ids: DashMap<(TenantId, UserId), String>,
    pending: DashMap<[u8; LOGIN_ID_LEN], login::PendingLogin>,
    /// Пароль и ключ восстановления считаются отдельно: перебор пароля не мешает владельцу
    /// восстановить доступ.
    attempts: DashMap<(TenantId, Vec<u8>), login::Attempts>,
    verifier: AutonomousTokenVerifier,
    simulated_outage: AtomicBool,
}

impl Default for AuthVaultService {
    fn default() -> Self {
        Self::new()
    }
}

impl AuthVaultService {
    #[must_use]
    pub fn new() -> Self {
        let issuer_signing_key = SigningKey::generate(&mut OsRng);
        let verifier = AutonomousTokenVerifier::new(issuer_signing_key.verifying_key());
        Self {
            issuer_signing_key,
            opaque: RwLock::new(Arc::new(ServerSetup::new(&mut OsRng))),
            accounts: DashMap::new(),
            user_ids: DashMap::new(),
            pending: DashMap::new(),
            attempts: DashMap::new(),
            verifier,
            simulated_outage: AtomicBool::new(false),
        }
    }

    /// Секрет сервера для `OPAQUE`. Без него не войдет никто, поэтому он хранится в базе
    /// вместе с аккаунтами.
    #[must_use]
    pub fn export_opaque_setup(&self) -> Vec<u8> {
        self.opaque_setup().serialize().to_vec()
    }

    pub fn restore_opaque_setup(&self, raw: &[u8]) -> Result<(), AuthVaultError> {
        let setup = ServerSetup::deserialize(raw).map_err(|_| AuthVaultError::CorruptSetup)?;
        *self.opaque.write().unwrap_or_else(PoisonError::into_inner) = Arc::new(setup);
        Ok(())
    }

    fn opaque_setup(&self) -> Arc<ServerSetup<OpaqueSuite>> {
        Arc::clone(&self.opaque.read().unwrap_or_else(PoisonError::into_inner))
    }

    #[must_use]
    pub fn export_autonomous_verifier(&self) -> AutonomousTokenVerifier {
        self.verifier.clone()
    }

    /// Имитация отказа сервиса (для тестов устойчивости).
    pub fn set_simulated_outage(&self, is_down: bool) {
        self.simulated_outage.store(is_down, Ordering::SeqCst);
    }

    fn check_available(&self) -> Result<(), AuthVaultError> {
        if self.simulated_outage.load(Ordering::Relaxed) {
            return Err(AuthVaultError::ServiceUnavailable);
        }
        Ok(())
    }
}

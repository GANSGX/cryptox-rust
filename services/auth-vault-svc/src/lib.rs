//! `auth-vault-svc` — Изолированный микросервис Zero-Knowledge авторизации,
//! сессионных токенов (`PASETO v4 / Ed25519` модель) и Облачного Сейфа Ключей (`EncryptedVaultBlob`).
//!
//! Архитектурные гарантии (IETF RFC 9750 / NIST SP 800-207 / Bulkhead Pattern):
//! 1. Сервер никогда не получает пароль или ключ расшифровки сейфа: вход выполняется по одноразовому
//!    криптографическому вызову (`Challenge-Response Ed25519` с защитой от Replay-атак).
//! 2. Выпускаемые `SignedSessionToken` проверяются шлюзом `edge-gateway` через автономный
//!    `AutonomousTokenVerifier` (только по публичному ключу `Ed25519`, 0 сетевых походов в `auth-vault-svc`).
//! 3. Если `auth-vault-svc` падает или перезагружается, `AutonomousTokenVerifier` продолжает обслуживать
//!    все 100 000+ активных соединений без единого обрыва чатов.
//! 4. Обновление `EncryptedVaultBlob` защищено от атак отката версии (`Vault Rollback Attack`).

mod accounts;
mod error;
mod login;
mod token_verifier;

pub use error::AuthVaultError;
pub use token_verifier::{AutonomousTokenVerifier, VerifiedSessionClaims};

use cryptox_proto::{
    ChallengeId, EncryptedVaultBlob, LoginChallengeResponse, PublicKeyBundle, TenantId, UserId,
};
use dashmap::DashMap;
use ed25519_dalek::{SigningKey, VerifyingKey};
use rand_core::OsRng;
use std::sync::atomic::{AtomicBool, Ordering};

/// Время жизни одноразового челленджа входа (60 секунд).
pub const LOGIN_CHALLENGE_TTL_MS: u64 = 60_000;

/// Время жизни сессионного токена по умолчанию (24 часа).
pub const DEFAULT_SESSION_TOKEN_TTL_MS: u64 = 24 * 60 * 60 * 1000;

/// Максимальное число одновременно ожидающих челленджей входа (защита от OOM DoS флуда).
pub const MAX_PENDING_CHALLENGES: usize = 32_768;

/// Максимальный размер кэша проверенных дайджестов токенов на шлюзе (защита от Unbounded Memory).
pub const MAX_VERIFIED_TOKEN_CACHE_ENTRIES: usize = 131_072;

/// Максимальное число неудачных попыток входа подряд до временной блокировки аккаунта (OWASP ASVS V2).
pub const MAX_FAILED_LOGIN_ATTEMPTS: u32 = 5;

/// Длительность блокировки аккаунта при обнаружении брутфорса (5 минут = 300 000 мс).
pub const ACCOUNT_LOCKOUT_DURATION_MS: u64 = 300_000;

#[derive(Clone, Copy, Debug, Default)]
struct BruteForceState {
    failed_attempts: u32,
    locked_until_ms: u64,
}

#[derive(Clone)]
struct StoredUserAccount {
    tenant_id: TenantId,
    user_id: UserId,
    username: String,
    auth_verifying_key: VerifyingKey,
    auth_argon2_salt: Vec<u8>,
    auth_m_cost_kib: u32,
    auth_t_cost: u32,
    auth_p_cost: u32,
    public_key_bundle: PublicKeyBundle,
    vault_blob: EncryptedVaultBlob,
}

struct PendingLoginChallenge {
    challenge_resp: LoginChallengeResponse,
}

/// Изолированный микросервис `AuthVaultService`.
pub struct AuthVaultService {
    issuer_signing_key: SigningKey,
    /// Шардированная таблица аккаунтов по `(TenantId, UserId)`.
    accounts_by_id: DashMap<(TenantId, UserId), StoredUserAccount>,
    /// Шардированный индекс `(TenantId, username_lowercase) -> UserId`.
    username_index: DashMap<(TenantId, String), UserId>,
    /// Одноразовые челленджи входа (`ChallengeId -> PendingLoginChallenge`).
    pending_challenges: DashMap<ChallengeId, PendingLoginChallenge>,
    /// Защита от перебора паролей (Brute-Force Tracker по `(TenantId, UserId)`).
    brute_force_tracker: DashMap<(TenantId, UserId), BruteForceState>,
    /// Локальный верификатор токенов для защищенных операций (`push_vault` / `pull_vault`).
    verifier: AutonomousTokenVerifier,
    /// Флаг симуляции падения сервиса для Chaos / Bulkhead тестирования.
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
            accounts_by_id: DashMap::with_capacity(16_384),
            username_index: DashMap::with_capacity(16_384),
            pending_challenges: DashMap::with_capacity(16_384),
            brute_force_tracker: DashMap::with_capacity(4_096),
            verifier,
            simulated_outage: AtomicBool::new(false),
        }
    }

    /// Экспортирует автономный `AutonomousTokenVerifier` (содержащий только публичный ключ `Ed25519`)
    /// для установки на `edge-gateway` и `messaging-svc`.
    #[must_use]
    pub fn export_autonomous_verifier(&self) -> AutonomousTokenVerifier {
        self.verifier.clone()
    }

    /// Включает или выключает симуляцию аварии сервиса (`Chaos / Bulkhead Test`).
    pub fn set_simulated_outage(&self, is_down: bool) {
        self.simulated_outage.store(is_down, Ordering::SeqCst);
    }

    #[inline]
    pub(crate) fn check_available(&self) -> Result<(), AuthVaultError> {
        if self.simulated_outage.load(Ordering::Relaxed) {
            return Err(AuthVaultError::ServiceUnavailable);
        }
        Ok(())
    }
}

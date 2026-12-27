//! `user-directory-svc`: поиск людей по `@username`.
//!
//! - Точный поиск идет по хеш-таблице, поиск по началу имени по отсортированному индексу.
//! - Область поиска берется из подписанного токена: чужая организация не видна.
//! - Ключи принимаются только с подписью владельца, замену подписывают прежние ключи.
//! - Токены проверяются на месте, поэтому поиск работает и без сервиса входа.
//!
//! Что сервер не подменил ключи, доказывает открытый журнал (`key-log-svc`).

mod error;

use auth_vault_svc::AutonomousTokenVerifier;
use cryptox_e2ee::{verify_handover, verify_public_keys};
use cryptox_proto::{
    DirectoryEntryProto, PublicKeyBundle, SearchUsersResponse, SignedSessionToken, TenantId, UserId,
};
use dashmap::DashMap;
use std::{
    collections::BTreeMap,
    sync::{
        Arc, RwLock,
        atomic::{AtomicBool, Ordering},
    },
};

/// Максимальное число результатов за один поисковый запрос (защита от скрейпинга и OOM).
pub const MAX_DIRECTORY_SEARCH_LIMIT: usize = 50;

pub use error::DirectoryError;

/// Имена людей одной организации по алфавиту.
type PrefixIndex = RwLock<BTreeMap<String, UserId>>;

pub struct UserDirectoryService {
    verifier: AutonomousTokenVerifier,
    /// Быстрый O(1) доступ к карточке сотрудника по `(TenantId, UserId)`.
    entries_by_id: DashMap<(TenantId, UserId), Arc<DirectoryEntryProto>>,
    /// Быстрый O(1) доступ к карточке сотрудника по точному `(TenantId, username_lowercase)`.
    entries_by_username: DashMap<(TenantId, String), Arc<DirectoryEntryProto>>,
    prefixes: DashMap<TenantId, Arc<PrefixIndex>>,
    /// Флаг симуляции падения `user-directory-svc` для Chaos/Bulkhead тестов.
    simulated_outage: AtomicBool,
}

impl UserDirectoryService {
    #[must_use]
    pub fn new(verifier: AutonomousTokenVerifier) -> Self {
        Self {
            verifier,
            entries_by_id: DashMap::with_capacity(65_536),
            entries_by_username: DashMap::with_capacity(65_536),
            prefixes: DashMap::new(),
            simulated_outage: AtomicBool::new(false),
        }
    }

    /// Включает или выключает симуляцию аварии сервиса (`Chaos / Bulkhead Test`).
    pub fn set_simulated_outage(&self, is_down: bool) {
        self.simulated_outage.store(is_down, Ordering::SeqCst);
    }

    #[inline]
    fn check_available(&self) -> Result<(), DirectoryError> {
        if self.simulated_outage.load(Ordering::Relaxed) {
            return Err(DirectoryError::ServiceUnavailable);
        }
        Ok(())
    }

    fn normalize_username(raw: &str) -> Result<String, DirectoryError> {
        let trimmed = raw.trim().trim_start_matches('@').to_ascii_lowercase();
        if trimmed.len() < 3 || trimmed.len() > 32 {
            return Err(DirectoryError::InvalidUsername);
        }
        if !trimmed
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
        {
            return Err(DirectoryError::InvalidUsername);
        }
        Ok(trimmed)
    }

    fn normalize_prefix(raw: &str) -> Result<String, DirectoryError> {
        let trimmed = raw.trim().trim_start_matches('@').to_ascii_lowercase();
        if trimmed.is_empty() || trimmed.len() > 32 {
            return Err(DirectoryError::InvalidUsername);
        }
        if !trimmed
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
        {
            return Err(DirectoryError::InvalidUsername);
        }
        Ok(trimmed)
    }

    /// Публикует или обновляет (ротирует) карточку и публичный пакет ключей `PublicKeyBundle` сотрудника.
    ///
    /// Проверяет:
    /// 1. Подлинность сессионного токена (или прямую системную синхронизацию при регистрации);
    /// 2. Самоподпись `Ed25519` внутри `PublicKeyBundle` (`UserIdentity::verify_peer_bundle`);
    /// 3. Что новые ключи подписаны прежними и версия выросла ровно на один.
    pub fn publish_or_rotate_entry(
        &self,
        token: &SignedSessionToken,
        username: &str,
        display_name: &str,
        bundle: PublicKeyBundle,
        now_ms: u64,
    ) -> Result<Arc<DirectoryEntryProto>, DirectoryError> {
        self.check_available()?;

        let claims = self.verifier.verify_token(token, now_ms)?;
        self.upsert_verified_entry(
            claims.tenant_id,
            claims.user_id,
            username,
            display_name,
            bundle,
        )
    }

    /// Внутренняя верифицированная публикация/ротация записи (используется как при RPC с токеном,
    /// так и при пакетной загрузке оргструктуры компании).
    pub fn upsert_verified_entry(
        &self,
        tenant_id: TenantId,
        user_id: UserId,
        username: &str,
        display_name: &str,
        bundle: PublicKeyBundle,
    ) -> Result<Arc<DirectoryEntryProto>, DirectoryError> {
        self.check_available()?;

        let norm_username = Self::normalize_username(username)?;

        // 1. Криптографическая проверка самоподписи `PublicKeyBundle` (защита от MITM)
        if verify_public_keys(&bundle)? != (tenant_id, user_id) || bundle.username != norm_username
        {
            return Err(DirectoryError::UnauthorizedKeyPublish);
        }

        // 2. Проверка конфликта @username и защита от отката версии ключа (Key Version Rollback)
        if let Some(existing_by_uname) = self
            .entries_by_username
            .get(&(tenant_id, norm_username.clone()))
            && existing_by_uname.user_id != user_id.to_vec()
        {
            return Err(DirectoryError::UsernameConflict);
        }

        if let Some(existing) = self.entries_by_id.get(&(tenant_id, user_id))
            && let Some(old) = &existing.public_key_bundle
        {
            if bundle.key_version != old.key_version.saturating_add(1) {
                return Err(DirectoryError::KeyVersionRollback {
                    current: old.key_version,
                    attempted: bundle.key_version,
                });
            }
            verify_handover(old, &bundle)
                .map_err(|_| DirectoryError::IdentitySigningKeySubstitution)?;
        }

        let index = self.prefixes.entry(tenant_id).or_default().clone();
        index
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .insert(norm_username.clone(), user_id);

        let entry = Arc::new(DirectoryEntryProto {
            tenant_id: tenant_id.to_vec(),
            user_id: user_id.to_vec(),
            username: norm_username.clone(),
            display_name: display_name.trim().to_string(),
            public_key_bundle: Some(bundle),
        });

        self.entries_by_id
            .insert((tenant_id, user_id), entry.clone());
        self.entries_by_username
            .insert((tenant_id, norm_username), entry.clone());

        Ok(entry)
    }

    /// Меняет имя, которое видят люди. Ключи и `@username` остаются прежними.
    pub fn rename_entry(
        &self,
        tenant_id: TenantId,
        user_id: UserId,
        display_name: &str,
    ) -> Result<(), DirectoryError> {
        self.check_available()?;
        let mut entry = self
            .entries_by_id
            .get_mut(&(tenant_id, user_id))
            .ok_or(DirectoryError::UserNotFound)?;
        let renamed = Arc::new(DirectoryEntryProto {
            display_name: display_name.trim().to_string(),
            ..(**entry).clone()
        });
        *entry = Arc::clone(&renamed);
        drop(entry);
        self.entries_by_username
            .insert((tenant_id, renamed.username.clone()), renamed);
        Ok(())
    }

    /// Точный поиск сотрудника по `@username` за O(1) (для мгновенного входа в личный чат).
    /// Строго изолирован внутри `claims.tenant_id` вызывающего сотрудника.
    pub fn get_by_username(
        &self,
        token: &SignedSessionToken,
        username: &str,
        now_ms: u64,
    ) -> Result<Arc<DirectoryEntryProto>, DirectoryError> {
        self.check_available()?;

        let claims = self.verifier.verify_token(token, now_ms)?;
        let norm_username = Self::normalize_username(username)?;

        let entry = self
            .entries_by_username
            .get(&(claims.tenant_id, norm_username))
            .ok_or(DirectoryError::UserNotFound)?;

        Ok(entry.value().clone())
    }

    /// Точный поиск карточки и ключей сотрудника по `UserId` за O(1).
    pub fn get_by_user_id(
        &self,
        token: &SignedSessionToken,
        target_user_id: UserId,
        now_ms: u64,
    ) -> Result<Arc<DirectoryEntryProto>, DirectoryError> {
        self.check_available()?;

        let claims = self.verifier.verify_token(token, now_ms)?;
        let entry = self
            .entries_by_id
            .get(&(claims.tenant_id, target_user_id))
            .ok_or(DirectoryError::UserNotFound)?;

        Ok(entry.value().clone())
    }

    /// Префиксный поиск сотрудников по первым буквам `@username` (например, `@al` -> `alice`, `alex`...)
    /// по базе в 100 000+ сотрудников компании за O(log N + K).
    pub fn search_by_prefix(
        &self,
        token: &SignedSessionToken,
        prefix: &str,
        limit: usize,
        now_ms: u64,
    ) -> Result<SearchUsersResponse, DirectoryError> {
        self.check_available()?;

        let claims = self.verifier.verify_token(token, now_ms)?;
        let norm_prefix = Self::normalize_prefix(prefix)?;
        let capped_limit = limit.clamp(1, MAX_DIRECTORY_SEARCH_LIMIT);

        let Some(index) = self.prefixes.get(&claims.tenant_id).map(|r| Arc::clone(&r)) else {
            return Ok(SearchUsersResponse::default());
        };
        let matched_ids: Vec<UserId> = index
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .range(norm_prefix.clone()..)
            .take_while(|(name, _)| name.starts_with(&norm_prefix))
            .take(capped_limit)
            .map(|(_, id)| *id)
            .collect();

        let mut results = Vec::with_capacity(matched_ids.len());
        for uid in matched_ids {
            if let Some(entry) = self.entries_by_id.get(&(claims.tenant_id, uid)) {
                results.push((**entry.value()).clone());
            }
        }

        Ok(SearchUsersResponse { entries: results })
    }
}

//! Реестр сессий входа.
//!
//! Токен знает только браузер, сервер хранит его `BLAKE3`-хэш: дамп реестра или базы
//! не дает войти в чужой аккаунт. Записи лежат на диске и переживают перезапуск.

use crate::hex::to_hex;
use cryptox_proto::TenantId;
use cryptox_storage::{EncryptedStorageEngine, PersistedSession};
use dashmap::DashMap;
use rand_core::{OsRng, RngCore};
use std::sync::Arc;

const SESSION_IDLE_TTL_MS: u64 = 7 * 24 * 60 * 60 * 1000;
pub const SESSION_ABSOLUTE_TTL_MS: u64 = 30 * 24 * 60 * 60 * 1000;
const MAX_SESSIONS_PER_USER: usize = 32;
/// Время последнего использования пишется на диск не чаще раза в час.
const PERSIST_INTERVAL_MS: u64 = 60 * 60 * 1000;

pub type SessionKey = [u8; 32];

struct SessionRecord {
    data: PersistedSession,
    persisted_ms: u64,
}

fn is_expired(session: &PersistedSession, now_ms: u64) -> bool {
    now_ms.saturating_sub(session.last_used_ms) >= SESSION_IDLE_TTL_MS
        || now_ms.saturating_sub(session.created_ms) >= SESSION_ABSOLUTE_TTL_MS
}

#[derive(Default)]
pub struct SessionRegistry {
    sessions: DashMap<SessionKey, SessionRecord>,
    disk: Option<(TenantId, Arc<EncryptedStorageEngine>)>,
}

impl SessionRegistry {
    /// Загружает действующие сессии с диска. Без хранилища реестр живет только в памяти.
    pub fn open(
        tenant_id: TenantId,
        storage: Option<Arc<EncryptedStorageEngine>>,
        now_ms: u64,
    ) -> Result<Self, String> {
        let registry = Self {
            sessions: DashMap::new(),
            disk: storage.map(|s| (tenant_id, s)),
        };
        if let Some((tenant, storage)) = &registry.disk {
            let saved = storage
                .load_all_sessions(*tenant)
                .map_err(|e| format!("не удалось прочитать сессии: {e}"))?;
            for (key, data) in saved {
                let persisted_ms = data.last_used_ms;
                registry
                    .sessions
                    .insert(key, SessionRecord { data, persisted_ms });
            }
        }
        registry.purge_expired(now_ms);
        Ok(registry)
    }

    /// Создает сессию и возвращает токен для cookie. Сам токен на сервере не сохраняется.
    pub fn issue(&self, username: &str, now_ms: u64) -> String {
        let mut own: Vec<(u64, SessionKey)> = self
            .sessions
            .iter()
            .filter(|r| r.data.username == username)
            .map(|r| (r.data.last_used_ms, *r.key()))
            .collect();
        if own.len() >= MAX_SESSIONS_PER_USER {
            own.sort_unstable();
            let extra = own.len() + 1 - MAX_SESSIONS_PER_USER;
            let oldest: Vec<SessionKey> = own.iter().take(extra).map(|(_, key)| *key).collect();
            self.remove(&oldest);
        }

        let mut raw = [0u8; 32];
        OsRng.fill_bytes(&mut raw);
        let token = to_hex(&raw);
        let key = Self::key_for(&token);
        let data = PersistedSession {
            username: username.to_string(),
            created_ms: now_ms,
            last_used_ms: now_ms,
        };
        self.persist(key, &data);
        self.sessions.insert(
            key,
            SessionRecord {
                data,
                persisted_ms: now_ms,
            },
        );
        token
    }

    /// Возвращает владельца действующей сессии и продлевает ее.
    pub fn resolve(&self, key: &SessionKey, now_ms: u64) -> Option<String> {
        let mut rec = self.sessions.get_mut(key)?;
        if is_expired(&rec.data, now_ms) {
            drop(rec);
            self.remove(&[*key]);
            return None;
        }
        rec.data.last_used_ms = rec.data.last_used_ms.max(now_ms);
        if now_ms.saturating_sub(rec.persisted_ms) >= PERSIST_INTERVAL_MS {
            rec.persisted_ms = now_ms;
            self.persist(*key, &rec.data);
        }
        Some(rec.data.username.clone())
    }

    pub fn revoke(&self, key: &SessionKey) {
        self.remove(&[*key]);
    }

    /// Завершает все сессии пользователя (например, после сброса пароля).
    pub fn revoke_user(&self, username: &str) {
        self.remove_where(|data| data.username == username);
    }

    pub fn purge_expired(&self, now_ms: u64) {
        self.remove_where(|data| is_expired(data, now_ms));
    }

    fn remove_where(&self, matches: impl Fn(&PersistedSession) -> bool) {
        let keys: Vec<SessionKey> = self
            .sessions
            .iter()
            .filter(|r| matches(&r.data))
            .map(|r| *r.key())
            .collect();
        self.remove(&keys);
    }

    fn remove(&self, keys: &[SessionKey]) {
        for key in keys {
            self.sessions.remove(key);
        }
        if let Some((_, storage)) = &self.disk
            && let Err(e) = storage.delete_sessions(keys)
        {
            tracing::error!(error = %e, "завершенные сессии не удалены с диска");
        }
    }

    fn persist(&self, key: SessionKey, data: &PersistedSession) {
        if let Some((tenant, storage)) = &self.disk
            && let Err(e) = storage.put_session(*tenant, key, data)
        {
            tracing::error!(error = %e, "сессия не сохранена и пропадет после перезапуска");
        }
    }

    #[must_use]
    pub fn key_for(token: &str) -> SessionKey {
        *blake3::hash(token.as_bytes()).as_bytes()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn session_expires_and_is_revoked() {
        let reg = SessionRegistry::default();
        let token = reg.issue("anna", 1_000);
        let key = SessionRegistry::key_for(&token);
        assert_eq!(reg.resolve(&key, 2_000).as_deref(), Some("anna"));
        assert!(reg.resolve(&key, 2_000 + SESSION_IDLE_TTL_MS).is_none());

        let first = SessionRegistry::key_for(&reg.issue("anna", 1_000));
        let other = SessionRegistry::key_for(&reg.issue("boris", 1_000));
        reg.revoke_user("anna");
        assert!(reg.resolve(&first, 1_001).is_none());
        assert!(reg.resolve(&other, 1_001).is_some());
    }

    #[test]
    fn active_session_still_hits_absolute_limit() {
        let reg = SessionRegistry::default();
        let key = SessionRegistry::key_for(&reg.issue("anna", 0));
        let step = SESSION_IDLE_TTL_MS / 2;
        let mut now = 0;
        while now + step < SESSION_ABSOLUTE_TTL_MS {
            now += step;
            assert!(reg.resolve(&key, now).is_some());
        }
        assert!(reg.resolve(&key, SESSION_ABSOLUTE_TTL_MS).is_none());
    }

    #[test]
    fn sessions_per_user_are_bounded() {
        let reg = SessionRegistry::default();
        for i in 0..100 {
            reg.issue("anna", i);
        }
        assert_eq!(reg.sessions.len(), MAX_SESSIONS_PER_USER);
    }
}

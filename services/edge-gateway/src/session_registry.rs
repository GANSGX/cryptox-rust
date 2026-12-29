//! Реестр сессий входа.
//!
//! Токен знает только браузер, сервер хранит его `BLAKE3`-хэш: дамп реестра или базы
//! не дает войти в чужой аккаунт. Записи лежат на диске и переживают перезапуск.

mod devices;

pub use devices::{Devices, device_id};

use crate::{hex::to_hex, visit::Visit};
use cryptox_proto::TenantId;
use cryptox_storage::{EncryptedStorageEngine, PersistedSession};
use dashmap::DashMap;
use rand_core::{OsRng, RngCore};
use std::{collections::HashSet, sync::Arc};

const SESSION_IDLE_TTL_MS: u64 = 7 * 24 * 60 * 60 * 1000;
pub const SESSION_ABSOLUTE_TTL_MS: u64 = 30 * 24 * 60 * 60 * 1000;
const MAX_SESSIONS_PER_USER: usize = 32;
/// Пока вход новый, он не может завершать более ранние и менять пароль: иначе вор, узнавший
/// пароль, сразу выгнал бы хозяина.
const NEW_SESSION_MS: u64 = 24 * 60 * 60 * 1000;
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

fn is_new(session: &PersistedSession, now_ms: u64) -> bool {
    now_ms.saturating_sub(session.created_ms) < NEW_SESSION_MS
}

#[derive(Default)]
pub struct SessionRegistry {
    sessions: DashMap<SessionKey, SessionRecord>,
    /// Сессии каждого человека. Блокировка берется только отдельно от `sessions`.
    by_user: DashMap<String, HashSet<SessionKey>>,
    /// `None` только в тестах самого реестра.
    disk: Option<(TenantId, Arc<EncryptedStorageEngine>)>,
}

impl SessionRegistry {
    /// Загружает действующие сессии с диска.
    pub fn open(
        tenant_id: TenantId,
        storage: Arc<EncryptedStorageEngine>,
        now_ms: u64,
    ) -> Result<Self, String> {
        let registry = Self {
            sessions: DashMap::new(),
            by_user: DashMap::new(),
            disk: Some((tenant_id, storage)),
        };
        if let Some((tenant, storage)) = &registry.disk {
            let saved = storage
                .load_all_sessions(*tenant)
                .map_err(|e| format!("не удалось прочитать сессии: {e}"))?;
            for (key, data) in saved {
                let persisted_ms = data.last_used_ms;
                registry.insert(key, SessionRecord { data, persisted_ms });
            }
        }
        registry.purge_expired(now_ms);
        Ok(registry)
    }

    fn insert(&self, key: SessionKey, record: SessionRecord) {
        self.by_user
            .entry(record.data.username.clone())
            .or_default()
            .insert(key);
        self.sessions.insert(key, record);
    }

    fn keys_of(&self, username: &str) -> Vec<SessionKey> {
        self.by_user
            .get(username)
            .map(|keys| keys.iter().copied().collect())
            .unwrap_or_default()
    }

    /// Создает сессию и возвращает токен для cookie. Сам токен на сервере не сохраняется.
    /// Когда входов слишком много, место уступает самый давно не нужный. Сначала из новых: иначе
    /// вор вытеснил бы хозяина, просто входя много раз подряд.
    /// `is_announced`: о входе появится уведомление.
    pub fn issue(&self, username: &str, visit: &Visit, is_announced: bool, now_ms: u64) -> String {
        let mut own: Vec<(bool, u64, SessionKey)> = self
            .keys_of(username)
            .into_iter()
            .filter_map(|key| {
                let session = &self.sessions.get(&key)?.data;
                let is_settled = !is_new(session, now_ms);
                Some((is_settled, session.last_used_ms, key))
            })
            .collect();
        if own.len() >= MAX_SESSIONS_PER_USER {
            own.sort_unstable();
            let extra = own.len() + 1 - MAX_SESSIONS_PER_USER;
            let oldest: Vec<SessionKey> = own.iter().take(extra).map(|(.., key)| *key).collect();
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
            device_name: visit.name.clone(),
            device_model: visit.model.clone(),
            last_address: visit.address.clone(),
            is_announced,
        };
        self.persist(&[(key, data.clone())]);
        self.insert(
            key,
            SessionRecord {
                data,
                persisted_ms: now_ms,
            },
        );
        token
    }

    /// Возвращает владельца действующей сессии и продлевает ее. На диск не обращается:
    /// время записывает `save_activity`, просроченное удаляет `purge_expired`.
    pub fn resolve(&self, key: &SessionKey, now_ms: u64) -> Option<String> {
        let mut rec = self.sessions.get_mut(key)?;
        if is_expired(&rec.data, now_ms) {
            return None;
        }
        rec.data.last_used_ms = rec.data.last_used_ms.max(now_ms);
        Some(rec.data.username.clone())
    }

    /// Запоминает, с какого браузера и адреса пришли сейчас. Заодно получают название входы,
    /// открытые до появления списка устройств. На диск попадает с ближайшим `save_activity`.
    pub fn note_visit(&self, key: &SessionKey, visit: &Visit) {
        let Some(mut rec) = self.sessions.get_mut(key) else {
            return;
        };
        let mut is_changed = false;
        let mut note = |known: &mut String, seen: &String| {
            if known != seen {
                known.clone_from(seen);
                is_changed = true;
            }
        };
        if !visit.address.is_empty() {
            note(&mut rec.data.last_address, &visit.address);
        }
        if !visit.name.is_empty() {
            note(&mut rec.data.device_name, &visit.name);
            note(&mut rec.data.device_model, &visit.model);
        }
        if is_changed {
            rec.persisted_ms = 0;
        }
    }

    /// Сохраняет время последнего использования сессий одной записью на диск.
    pub fn save_activity(&self, now_ms: u64) {
        let used: Vec<_> = self
            .sessions
            .iter_mut()
            .filter(|rec| {
                rec.data.last_used_ms.saturating_sub(rec.persisted_ms) >= PERSIST_INTERVAL_MS
            })
            .map(|mut rec| {
                rec.persisted_ms = now_ms;
                (*rec.key(), rec.data.clone())
            })
            .collect();
        self.persist(&used);
    }

    pub fn revoke(&self, key: &SessionKey) {
        self.remove(&[*key]);
    }

    /// Завершает все сессии пользователя (например, после сброса пароля).
    pub fn revoke_user(&self, username: &str) {
        self.remove(&self.keys_of(username));
    }

    /// Завершает все сессии человека, кроме этой.
    pub fn revoke_others(&self, username: &str, own: &SessionKey) {
        let mut keys = self.keys_of(username);
        keys.retain(|key| key != own);
        self.remove(&keys);
    }

    pub fn purge_expired(&self, now_ms: u64) {
        let keys: Vec<SessionKey> = self
            .sessions
            .iter()
            .filter(|rec| is_expired(&rec.data, now_ms))
            .map(|rec| *rec.key())
            .collect();
        self.remove(&keys);
    }

    fn remove(&self, keys: &[SessionKey]) {
        for key in keys {
            if let Some((_, removed)) = self.sessions.remove(key) {
                self.by_user
                    .remove_if_mut(&removed.data.username, |_, keys| {
                        keys.remove(key);
                        keys.is_empty()
                    });
            }
        }
        if let Some((_, storage)) = &self.disk
            && let Err(e) = storage.delete_sessions(keys)
        {
            tracing::error!(error = %e, "завершенные сессии не удалены с диска");
        }
    }

    fn persist(&self, sessions: &[(SessionKey, PersistedSession)]) {
        if let Some((tenant, storage)) = &self.disk
            && let Err(e) = storage.put_sessions(*tenant, sessions)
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
        let token = reg.issue("anna", &Visit::default(), true, 1_000);
        let key = SessionRegistry::key_for(&token);
        assert_eq!(reg.resolve(&key, 2_000).as_deref(), Some("anna"));
        assert!(reg.resolve(&key, 2_000 + SESSION_IDLE_TTL_MS).is_none());

        let first = SessionRegistry::key_for(&reg.issue("anna", &Visit::default(), true, 1_000));
        let other = SessionRegistry::key_for(&reg.issue("boris", &Visit::default(), true, 1_000));
        reg.revoke_user("anna");
        assert!(reg.resolve(&first, 1_001).is_none());
        assert!(reg.resolve(&other, 1_001).is_some());
    }

    #[test]
    fn active_session_still_hits_absolute_limit() {
        let reg = SessionRegistry::default();
        let key = SessionRegistry::key_for(&reg.issue("anna", &Visit::default(), true, 0));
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
        let owner = SessionRegistry::key_for(&reg.issue("anna", &Visit::default(), true, 0));
        for i in 0..100 {
            reg.issue("anna", &Visit::default(), true, NEW_SESSION_MS + i);
        }
        assert!(reg.resolve(&owner, NEW_SESSION_MS + 100).is_some());
        assert_eq!(reg.sessions.len(), MAX_SESSIONS_PER_USER);
        assert_eq!(reg.keys_of("anna").len(), MAX_SESSIONS_PER_USER);
        reg.revoke_user("anna");
        assert!(reg.sessions.is_empty() && reg.by_user.is_empty());
    }
}

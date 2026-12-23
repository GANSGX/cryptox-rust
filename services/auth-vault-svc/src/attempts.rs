//! Счетчики попыток входа по паролю (схема OWASP «device cookies»).
//!
//! Устройства, с которых в аккаунт уже входили, считаются каждое отдельно, а все незнакомые
//! вместе. Посторонний может закрыть вход только незнакомым устройствам, хозяина на своем
//! телефоне или компьютере это не касается.
//!
//! Попыткой считается каждое начало входа. Подбирающий пароль узнает результат у себя и второй
//! шаг не отправляет, поэтому считать только неудачные завершения бесполезно.

use crate::AuthVaultError;
use cryptox_proto::TenantId;
use dashmap::DashMap;

/// Метка устройства из его cookie.
pub type DeviceNonce = [u8; 16];

/// Столько попыток без успеха разрешено за `ATTEMPT_WINDOW_MS`.
pub const MAX_FAILED_LOGIN_ATTEMPTS: u32 = 5;
pub const ATTEMPT_WINDOW_MS: u64 = 5 * 60 * 1000;
/// Первая пауза. Каждая следующая вдвое длиннее, но не больше `MAX_LOCKOUT_MS`.
pub const FIRST_LOCKOUT_MS: u64 = 5 * 60 * 1000;
pub const MAX_LOCKOUT_MS: u64 = 60 * 60 * 1000;
/// После суток тишины паузы снова начинаются с короткой.
const LOCKOUT_MEMORY_MS: u64 = 24 * 60 * 60 * 1000;

/// Чьи попытки считаются вместе. `None`: все незнакомые устройства.
#[derive(Clone, PartialEq, Eq, Hash)]
pub(crate) struct AttemptKey {
    pub tenant_id: TenantId,
    pub username: String,
    pub device: Option<DeviceNonce>,
}

#[derive(Default)]
struct Attempts {
    count: u32,
    lockouts: u32,
    window_start_ms: u64,
    locked_until_ms: u64,
}

impl Attempts {
    fn is_forgotten(&self, now_ms: u64) -> bool {
        let memory = if self.lockouts > 0 {
            LOCKOUT_MEMORY_MS
        } else {
            ATTEMPT_WINDOW_MS
        };
        now_ms >= self.locked_until_ms
            && now_ms.saturating_sub(self.window_start_ms.max(self.locked_until_ms)) >= memory
    }

    fn count(&mut self, now_ms: u64) -> Result<(), AuthVaultError> {
        if now_ms < self.locked_until_ms {
            return Err(AuthVaultError::AccountTemporarilyLocked {
                locked_until_ms: self.locked_until_ms,
            });
        }
        if self.is_forgotten(now_ms) {
            *self = Self::default();
        }
        if now_ms.saturating_sub(self.window_start_ms) >= ATTEMPT_WINDOW_MS {
            self.window_start_ms = now_ms;
            self.count = 0;
        }
        if self.count >= MAX_FAILED_LOGIN_ATTEMPTS {
            let pause = FIRST_LOCKOUT_MS << self.lockouts.min(8);
            self.locked_until_ms = now_ms.saturating_add(pause.min(MAX_LOCKOUT_MS));
            self.lockouts = self.lockouts.saturating_add(1);
            self.window_start_ms = now_ms;
            self.count = 0;
            return Err(AuthVaultError::AccountTemporarilyLocked {
                locked_until_ms: self.locked_until_ms,
            });
        }
        self.count += 1;
        Ok(())
    }
}

#[derive(Default)]
pub(crate) struct AttemptBook {
    attempts: DashMap<AttemptKey, Attempts>,
}

impl AttemptBook {
    /// Учитывает попытку и возвращает счетчик, на который она записана. Знакомое устройство,
    /// исчерпавшее свои попытки, дальше считается незнакомым.
    pub fn count(&self, key: AttemptKey, now_ms: u64) -> Result<AttemptKey, AuthVaultError> {
        if key.device.is_some() && self.count_exact(&key, now_ms).is_ok() {
            return Ok(key);
        }
        let shared = AttemptKey {
            device: None,
            ..key
        };
        self.count_exact(&shared, now_ms)?;
        Ok(shared)
    }

    fn count_exact(&self, key: &AttemptKey, now_ms: u64) -> Result<(), AuthVaultError> {
        self.attempts.entry(key.clone()).or_default().count(now_ms)
    }

    pub fn forget(&self, key: &AttemptKey) {
        self.attempts.remove(key);
    }

    pub fn prune(&self, now_ms: u64) {
        self.attempts.retain(|_, a| !a.is_forgotten(now_ms));
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    const NOW: u64 = 1_790_000_000_000;

    fn key(device: Option<DeviceNonce>) -> AttemptKey {
        AttemptKey {
            tenant_id: TenantId::new_v7(),
            username: "anna".to_string(),
            device,
        }
    }

    fn exhaust(book: &AttemptBook, key: &AttemptKey, now_ms: u64) -> u64 {
        for _ in 0..MAX_FAILED_LOGIN_ATTEMPTS {
            book.count(key.clone(), now_ms).ok();
        }
        match book.count(key.clone(), now_ms) {
            Err(AuthVaultError::AccountTemporarilyLocked { locked_until_ms }) => locked_until_ms,
            _ => panic!("пауза не наступила"),
        }
    }

    #[test]
    fn pauses_grow_up_to_an_hour_and_reset_after_a_quiet_day() {
        let book = AttemptBook::default();
        let key = key(None);
        let mut now = NOW;
        for minutes in [5, 10, 20, 40, 60, 60] {
            let until = exhaust(&book, &key, now);
            assert_eq!(until - now, minutes * 60_000);
            book.prune(until);
            now = until;
        }
        now += LOCKOUT_MEMORY_MS;
        book.prune(now);
        assert!(book.attempts.is_empty());
        assert_eq!(exhaust(&book, &key, now) - now, FIRST_LOCKOUT_MS);
    }

    #[test]
    fn a_known_device_is_not_affected_by_strangers_but_is_limited_itself() {
        let book = AttemptBook::default();
        let stranger = key(None);
        let own = AttemptKey {
            device: Some([7; 16]),
            ..stranger.clone()
        };
        exhaust(&book, &stranger, NOW);
        for _ in 0..MAX_FAILED_LOGIN_ATTEMPTS {
            assert!(book.count(own.clone(), NOW).unwrap() == own);
        }
        assert!(book.count(own.clone(), NOW).is_err());
        book.forget(&own);
        assert!(book.count(own, NOW).is_ok());
    }
}

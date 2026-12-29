//! Сессии глазами владельца: с каких устройств открыт аккаунт и какие можно завершить.

use super::{NEW_SESSION_MS, SessionKey, SessionRegistry, is_expired, is_new};
use cryptox_storage::PersistedSession;
use std::cmp::Reverse;

pub const DEVICE_ID_LEN: usize = 16;

/// Открытый вход.
pub struct Device {
    pub key: SessionKey,
    pub data: PersistedSession,
    /// Устройство, которое спрашивает.
    pub is_current: bool,
    pub can_end: bool,
}

pub struct Devices {
    /// Сначала то, которое спрашивает, дальше от недавно активных к давним.
    pub list: Vec<Device>,
    /// Спрашивающее устройство вошло не меньше суток назад.
    pub is_settled: bool,
    /// Когда спрашивающему устройству станет можно все. Ноль: уже можно.
    pub limited_until_ms: u64,
}

impl Device {
    /// Номер для приложения. Хэш токена остается на сервере.
    #[must_use]
    pub fn id(&self) -> [u8; DEVICE_ID_LEN] {
        device_id(&self.key)
    }
}

#[must_use]
pub fn device_id(key: &SessionKey) -> [u8; DEVICE_ID_LEN] {
    let mut id = [0u8; DEVICE_ID_LEN];
    blake3::Hasher::new_derive_key("cryptox 2026 device list id v1")
        .update(key)
        .finalize_xof()
        .fill(&mut id);
    id
}

impl SessionRegistry {
    /// Устройства владельца этой сессии. `None`, если сама она уже завершена.
    pub fn devices(&self, own: &SessionKey, now_ms: u64) -> Option<Devices> {
        let current = self.sessions.get(own)?.data.clone();
        if is_expired(&current, now_ms) {
            return None;
        }
        let mut list: Vec<Device> = self
            .keys_of(&current.username)
            .into_iter()
            .filter_map(|key| {
                let data = self.sessions.get(&key)?.data.clone();
                let is_current = key == *own;
                let is_later = data.created_ms >= current.created_ms;
                (!is_expired(&data, now_ms)).then(|| Device {
                    key,
                    is_current,
                    can_end: !is_current && (is_later || !is_new(&current, now_ms)),
                    data,
                })
            })
            .collect();
        list.sort_by_key(|device| Reverse((device.is_current, device.data.last_used_ms)));
        let is_limited = list
            .iter()
            .any(|device| !device.is_current && !device.can_end);
        Some(Devices {
            list,
            is_settled: !is_new(&current, now_ms),
            limited_until_ms: if is_limited {
                current.created_ms.saturating_add(NEW_SESSION_MS)
            } else {
                0
            },
        })
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::visit::Visit;

    fn enter(reg: &SessionRegistry, at_ms: u64) -> SessionKey {
        SessionRegistry::key_for(&reg.issue("anna", &Visit::default(), true, at_ms))
    }

    fn can_end(reg: &SessionRegistry, own: &SessionKey, other: &SessionKey, now_ms: u64) -> bool {
        let devices = reg.devices(own, now_ms).unwrap();
        let found = devices.list.iter().find(|d| d.key == *other).unwrap();
        found.can_end
    }

    #[test]
    fn a_new_device_cannot_end_earlier_ones_for_a_day() {
        let reg = SessionRegistry::default();
        let owner = enter(&reg, 1_000);
        assert_eq!(reg.devices(&owner, 1_000).unwrap().limited_until_ms, 0);

        let thief = enter(&reg, 2_000);
        assert!(!can_end(&reg, &thief, &owner, 3_000));
        let limited = reg.devices(&thief, 3_000).unwrap().limited_until_ms;
        assert_eq!(limited, 2_000 + NEW_SESSION_MS);
        // Хозяин зарегистрировался только что, но вошел раньше
        assert!(can_end(&reg, &owner, &thief, 3_000));
        assert_eq!(reg.devices(&owner, 3_000).unwrap().limited_until_ms, 0);

        assert!(!can_end(&reg, &thief, &owner, limited - 1));
        assert!(can_end(&reg, &thief, &owner, limited));
        assert_eq!(reg.devices(&thief, limited).unwrap().limited_until_ms, 0);
    }

    #[test]
    fn the_list_starts_with_the_current_device_and_skips_finished_ones() {
        let reg = SessionRegistry::default();
        let old = enter(&reg, 0);
        let own = enter(&reg, 10);
        let recent = enter(&reg, 20);
        reg.issue("boris", &Visit::default(), true, 30);
        let keys = |now_ms| -> Vec<SessionKey> {
            let devices = reg.devices(&own, now_ms).unwrap();
            devices.list.iter().map(|d| d.key).collect()
        };
        assert_eq!(keys(40), [own, recent, old]);
        let devices = reg.devices(&own, 40).unwrap();
        assert!(devices.list[0].is_current && !devices.list[0].can_end);
        assert_ne!(devices.list[0].id(), devices.list[1].id());

        let week = super::super::SESSION_IDLE_TTL_MS;
        reg.resolve(&own, week - 1);
        assert_eq!(keys(week), [own, recent]);
        reg.revoke_others("anna", &own);
        assert_eq!(keys(week), [own]);
        reg.revoke(&own);
        assert!(reg.devices(&own, week).is_none());
    }
}

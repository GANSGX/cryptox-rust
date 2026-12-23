//! Учет места под файлы: сколько занял каждый человек и какие загрузки он не закончил.
//! Точные данные лежат в карточках файлов на диске, отсюда берутся быстрые ответы.

use cryptox_proto::UserId;
use cryptox_storage::{MediaId, StoredMedia};
use dashmap::DashMap;
use std::collections::HashMap;

const MAX_PENDING_PER_USER: usize = 32;
const STALE_UPLOAD_MS: u64 = 24 * 60 * 60 * 1000;

#[derive(Default)]
struct Usage {
    bytes: u64,
    /// Номер загрузки и время ее начала.
    pending: HashMap<MediaId, u64>,
}

pub struct MediaLedger {
    quota_bytes: u64,
    users: DashMap<UserId, Usage>,
}

impl MediaLedger {
    pub fn new(quota_bytes: u64, saved: impl IntoIterator<Item = (MediaId, StoredMedia)>) -> Self {
        let ledger = Self {
            quota_bytes,
            users: DashMap::new(),
        };
        for (id, media) in saved {
            let Ok(owner) = UserId::from_slice(&media.owner_user_id) else {
                continue;
            };
            let mut usage = ledger.users.entry(owner).or_default();
            usage.bytes = usage.bytes.saturating_add(media.bytes);
            if !media.is_attached {
                usage.pending.insert(id, media.started_ms);
            }
        }
        ledger
    }

    /// Можно ли принять еще столько байтов.
    pub fn check(&self, owner: UserId, id: MediaId, added: u64) -> Result<(), String> {
        let Some(usage) = self.users.get(&owner) else {
            return Ok(());
        };
        if usage.bytes.saturating_add(added) > self.quota_bytes {
            return Err(
                "Место для файлов закончилось. Удалите ненужные файлы из чатов".to_string(),
            );
        }
        if !usage.pending.contains_key(&id) && usage.pending.len() >= MAX_PENDING_PER_USER {
            return Err("Слишком много незавершенных загрузок".to_string());
        }
        Ok(())
    }

    pub fn grew(&self, owner: UserId, id: MediaId, before: u64, after: u64, now_ms: u64) {
        let mut usage = self.users.entry(owner).or_default();
        usage.bytes = usage.bytes.saturating_sub(before).saturating_add(after);
        usage.pending.entry(id).or_insert(now_ms);
    }

    pub fn attached(&self, owner: UserId, id: MediaId) {
        if let Some(mut usage) = self.users.get_mut(&owner) {
            usage.pending.remove(&id);
        }
    }

    /// `id` нужен только для незаконченной загрузки.
    pub fn removed(&self, media: &StoredMedia, id: Option<MediaId>) {
        let Ok(owner) = UserId::from_slice(&media.owner_user_id) else {
            return;
        };
        if let Some(mut usage) = self.users.get_mut(&owner) {
            usage.bytes = usage.bytes.saturating_sub(media.bytes);
            if let Some(id) = id {
                usage.pending.remove(&id);
            }
        }
    }

    pub fn total_bytes(&self) -> u64 {
        self.users.iter().map(|usage| usage.bytes).sum()
    }

    /// Загрузки, которые начали давно и бросили.
    pub fn stale(&self, now_ms: u64) -> Vec<(UserId, MediaId)> {
        self.users
            .iter()
            .flat_map(|entry| {
                let owner = *entry.key();
                entry
                    .pending
                    .iter()
                    .filter(|(_, started)| now_ms.saturating_sub(**started) >= STALE_UPLOAD_MS)
                    .map(|(id, _)| (owner, *id))
                    .collect::<Vec<_>>()
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn space_is_counted_after_a_restart_and_released_on_delete() {
        let owner = UserId::new_v7();
        let media = |bytes, is_attached| StoredMedia {
            owner_user_id: owner.to_vec(),
            started_ms: 5,
            bytes,
            is_attached,
        };
        let saved = [([1; 16], media(60, true)), ([2; 16], media(30, false))];
        let ledger = MediaLedger::new(100, saved);
        assert!(ledger.check(owner, [2; 16], 10).is_ok());
        assert!(ledger.check(owner, [2; 16], 11).is_err());
        assert!(ledger.check(UserId::new_v7(), [2; 16], 90).is_ok());
        assert!(ledger.stale(6).is_empty());
        assert_eq!(ledger.stale(5 + STALE_UPLOAD_MS), [(owner, [2; 16])]);

        ledger.removed(&media(60, true), None);
        ledger.removed(&media(30, false), Some([2; 16]));
        assert!(ledger.check(owner, [3; 16], 100).is_ok());
        assert!(ledger.stale(u64::MAX).is_empty());

        for n in 0..MAX_PENDING_PER_USER {
            let id = [u8::try_from(n).unwrap_or(0) + 10; 16];
            ledger.grew(owner, id, 0, 1, 7);
        }
        assert!(ledger.check(owner, [9; 16], 1).is_err());
        ledger.attached(owner, [10; 16]);
        assert!(ledger.check(owner, [9; 16], 1).is_ok());
    }
}

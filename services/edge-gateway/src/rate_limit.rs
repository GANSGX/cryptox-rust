//! Ограничение частоты запросов по алгоритму GCRA: короткий всплеск разрешен, дальше запросы
//! проходят с постоянной скоростью. На одного клиента хранится одно число.

use dashmap::DashMap;
use std::{
    hash::Hash,
    net::IpAddr,
    sync::atomic::{AtomicU64, Ordering},
};

/// При таком числе записей ставшие ненужными удаляются, не дожидаясь фоновой уборки.
const CROWDED: usize = 65_536;
const MIN_CLEANUP_INTERVAL_MS: u64 = 1_000;
const MICROS_PER_MINUTE: u64 = 60_000_000;

#[derive(Clone, Copy, Debug)]
pub struct Quota {
    /// Сколько запросов можно сделать сразу.
    pub burst: u32,
    pub per_minute: u32,
}

pub struct RateLimiter<K: Eq + Hash> {
    /// Через сколько микросекунд возвращается один запрос.
    interval_us: u64,
    /// Насколько вперед можно израсходовать запросы.
    tolerance_us: u64,
    /// Когда клиент полностью восстановит запас.
    full_at_us: DashMap<K, u64>,
    cleaned_ms: AtomicU64,
}

impl<K: Eq + Hash> RateLimiter<K> {
    #[must_use]
    pub fn new(quota: Quota) -> Self {
        Self::spread(quota.burst, quota.per_minute, MICROS_PER_MINUTE)
    }

    /// Для редких действий: столько запросов в час, можно подряд.
    #[must_use]
    pub fn hourly(count: u32) -> Self {
        Self::spread(count, count, 60 * MICROS_PER_MINUTE)
    }

    fn spread(burst: u32, count: u32, period_us: u64) -> Self {
        let interval_us = period_us / u64::from(count.max(1));
        Self {
            interval_us,
            tolerance_us: interval_us.saturating_mul(u64::from(burst.max(1))),
            full_at_us: DashMap::new(),
            cleaned_ms: AtomicU64::new(0),
        }
    }

    /// Учитывает запрос. Отклоненный запрос запас не тратит.
    pub fn allow(&self, key: K, now_ms: u64) -> bool {
        if self.full_at_us.len() >= CROWDED {
            let cleaned = self.cleaned_ms.load(Ordering::Relaxed);
            if now_ms.saturating_sub(cleaned) >= MIN_CLEANUP_INTERVAL_MS {
                self.forget_idle(now_ms);
            }
        }
        let now_us = now_ms.saturating_mul(1_000);
        let mut full_at = self.full_at_us.entry(key).or_insert(now_us);
        let next = (*full_at).max(now_us).saturating_add(self.interval_us);
        if next.saturating_sub(now_us) > self.tolerance_us {
            return false;
        }
        *full_at = next;
        true
    }

    /// Забывает клиентов, запас которых уже полон.
    pub fn forget_idle(&self, now_ms: u64) {
        self.cleaned_ms.store(now_ms, Ordering::Relaxed);
        let now_us = now_ms.saturating_mul(1_000);
        self.full_at_us.retain(|_, full_at| *full_at > now_us);
    }
}

/// Один абонент IPv6 владеет целой сетью `/64`, поэтому считаем ее одним адресом.
#[must_use]
pub fn network_of(addr: IpAddr) -> IpAddr {
    match addr {
        IpAddr::V4(_) => addr,
        IpAddr::V6(v6) => v6.to_ipv4_mapped().map_or_else(
            || {
                let mut octets = v6.octets();
                octets[8..].fill(0);
                IpAddr::from(octets)
            },
            IpAddr::V4,
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn burst_then_steady_rate() {
        let limiter = RateLimiter::new(Quota {
            burst: 3,
            per_minute: 60,
        });
        let start = 1_000_000;
        let passed =
            |at: u64, tries: usize| (0..tries).filter(|_| limiter.allow("anna", at)).count();
        assert_eq!(passed(start, 10), 3);
        assert_eq!(passed(start + 999, 10), 0);
        assert_eq!(passed(start + 1_000, 10), 1, "отказы не продлевают паузу");
        assert_eq!(passed(start + 3_000, 10), 2);
        assert_eq!(passed(start + 60_000, 10), 3, "запас не копится");
        assert!(limiter.allow("boris", start + 60_000));

        limiter.forget_idle(start + 61_000);
        assert_eq!(limiter.full_at_us.len(), 1);
        limiter.forget_idle(start + 70_000);
        assert!(limiter.full_at_us.is_empty());
    }

    #[test]
    fn ipv6_subscriber_is_one_address() {
        let v6 = |tail| IpAddr::from([0x2001, 0xdb8, 0, 0, 0, 0, 0, tail]);
        assert_eq!(network_of(v6(1)), network_of(v6(2)));
        let v4 = IpAddr::from([10, 0, 0, 1]);
        assert_eq!(
            network_of(IpAddr::from([0, 0, 0, 0, 0, 0xffff, 0x0a00, 1])),
            v4
        );
        assert_eq!(network_of(v4), v4);
    }
}

//! Трехфазный предохранитель `Closed -> Open -> HalfOpen -> Closed`.

use super::RpcMeshError;
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicU8, AtomicU32, AtomicU64, Ordering};

/// Состояние 3-фазного автоматического предохранителя (`CircuitBreaker`).
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum CircuitState {
    /// Штатный режим: все запросы идут в микросервис.
    Closed = 0,
    /// Пробный режим авто-восстановления: пропускается ровно 1 проверочный запрос.
    HalfOpen = 1,
    /// Аварийное размыкание: запросы мгновенно отклоняются за O(1) без ожидания сети.
    Open = 2,
}

impl CircuitState {
    #[must_use]
    pub const fn from_u8(val: u8) -> Self {
        match val {
            1 => Self::HalfOpen,
            2 => Self::Open,
            _ => Self::Closed,
        }
    }

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Closed => "CLOSED",
            Self::HalfOpen => "HALF_OPEN",
            Self::Open => "OPEN",
        }
    }
}

/// Lock-Free 3-фазный предохранитель (`Closed -> Open -> HalfOpen -> Closed`).
pub struct CircuitBreaker {
    service_name: &'static str,
    state: AtomicU8,
    consecutive_failures: AtomicU32,
    failure_threshold: AtomicU32,
    recovery_cooldown_ms: AtomicU64,
    opened_at_ms: AtomicU64,
    trip_count: AtomicU64,
    auto_heal_count: AtomicU64,
    fast_rejected_count: AtomicU64,
}

impl CircuitBreaker {
    #[must_use]
    pub const fn new(
        service_name: &'static str,
        failure_threshold: u32,
        recovery_cooldown_ms: u64,
    ) -> Self {
        Self {
            service_name,
            state: AtomicU8::new(CircuitState::Closed as u8),
            consecutive_failures: AtomicU32::new(0),
            failure_threshold: AtomicU32::new(failure_threshold),
            recovery_cooldown_ms: AtomicU64::new(recovery_cooldown_ms),
            opened_at_ms: AtomicU64::new(0),
            trip_count: AtomicU64::new(0),
            auto_heal_count: AtomicU64::new(0),
            fast_rejected_count: AtomicU64::new(0),
        }
    }

    pub fn configure(&self, failure_threshold: u32, recovery_cooldown_ms: u64) {
        self.failure_threshold
            .store(failure_threshold.max(1), Ordering::SeqCst);
        self.recovery_cooldown_ms
            .store(recovery_cooldown_ms.max(1), Ordering::SeqCst);
    }

    #[must_use]
    pub fn state(&self) -> CircuitState {
        CircuitState::from_u8(self.state.load(Ordering::Acquire))
    }

    #[must_use]
    pub fn trip_count(&self) -> u64 {
        self.trip_count.load(Ordering::Relaxed)
    }

    #[must_use]
    pub fn auto_heal_count(&self) -> u64 {
        self.auto_heal_count.load(Ordering::Relaxed)
    }

    #[must_use]
    pub fn fast_rejected_count(&self) -> u64 {
        self.fast_rejected_count.load(Ordering::Relaxed)
    }

    /// Проверяет, можно ли пропустить запрос к микросервису в момент `now_ms`.
    pub fn allow_request(&self, now_ms: u64) -> Result<(), RpcMeshError> {
        match self.state() {
            CircuitState::Closed => Ok(()),
            CircuitState::Open => {
                let opened_at = self.opened_at_ms.load(Ordering::Acquire);
                let cooldown = self.recovery_cooldown_ms.load(Ordering::Relaxed);
                if now_ms.saturating_sub(opened_at) >= cooldown {
                    // Кулдаун истек: атомарно переводим Open -> HalfOpen ровно для одного потока-разведчика
                    if self
                        .state
                        .compare_exchange(
                            CircuitState::Open as u8,
                            CircuitState::HalfOpen as u8,
                            Ordering::AcqRel,
                            Ordering::Acquire,
                        )
                        .is_ok()
                    {
                        return Ok(());
                    }
                }
                self.fast_rejected_count.fetch_add(1, Ordering::Relaxed);
                Err(RpcMeshError::CircuitBreakerOpen(self.service_name))
            }
            CircuitState::HalfOpen => {
                // Пока пробный запрос в полете, остальные запросы отсекаются Fail-Fast
                self.fast_rejected_count.fetch_add(1, Ordering::Relaxed);
                Err(RpcMeshError::CircuitBreakerOpen(self.service_name))
            }
        }
    }

    /// Фиксирует успешный ответ микросервиса (при `HalfOpen` автоматически замыкает цепь в `Closed`).
    pub fn record_success(&self) {
        self.consecutive_failures.store(0, Ordering::Release);
        let prev = self
            .state
            .swap(CircuitState::Closed as u8, Ordering::AcqRel);
        if prev == CircuitState::HalfOpen as u8 {
            self.auto_heal_count.fetch_add(1, Ordering::Relaxed);
        }
    }

    /// Фиксирует сбой микросервиса (при достижении порога размыкает цепь в `Open`).
    pub fn record_failure(&self, now_ms: u64) {
        let current = self.state();
        if current == CircuitState::HalfOpen {
            self.opened_at_ms.store(now_ms, Ordering::Release);
            self.state
                .store(CircuitState::Open as u8, Ordering::Release);
            self.trip_count.fetch_add(1, Ordering::Relaxed);
            return;
        }

        let fails = self.consecutive_failures.fetch_add(1, Ordering::AcqRel) + 1;
        let threshold = self.failure_threshold.load(Ordering::Relaxed);
        if fails >= threshold {
            self.opened_at_ms.store(now_ms, Ordering::Release);
            let prev = self.state.swap(CircuitState::Open as u8, Ordering::AcqRel);
            if prev != CircuitState::Open as u8 {
                self.trip_count.fetch_add(1, Ordering::Relaxed);
            }
        }
    }

    /// Принудительно размыкает предохранитель в `OPEN` (для интерактивного полигона Chaos Engineering).
    pub fn force_trip_open(&self, now_ms: u64) {
        self.opened_at_ms.store(now_ms, Ordering::Release);
        let prev = self.state.swap(CircuitState::Open as u8, Ordering::AcqRel);
        if prev != CircuitState::Open as u8 {
            self.trip_count.fetch_add(1, Ordering::Relaxed);
        }
    }

    /// Переводит предохранитель через `HALF_OPEN -> CLOSED` с фиксацией авто-исцеления (Self-Healing).
    pub fn force_auto_heal_closed(&self) {
        self.consecutive_failures.store(0, Ordering::Release);
        let prev = self
            .state
            .swap(CircuitState::Closed as u8, Ordering::AcqRel);
        if prev != CircuitState::Closed as u8 {
            self.auto_heal_count.fetch_add(1, Ordering::Relaxed);
        }
    }
}

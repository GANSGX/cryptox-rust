//! Защита от повторной доставки.

use crate::error::CryptoError;

/// 64-шаговое скользящее окно защиты от Replay-атак (по стандарту IPsec ESP RFC 4303 / WireGuard).
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct ReplaySlidingWindow {
    max_step: u64,
    bitmap: u64,
}

impl ReplaySlidingWindow {
    /// Проверяет, не был ли шаг `step` уже принят ранее или вытеснен за пределы 64-шагового окна.
    pub(super) fn check_not_replayed(&self, step: u64) -> Result<(), CryptoError> {
        if step == 0 {
            return Err(CryptoError::ReplayAttackDetected(0));
        }
        if step > self.max_step {
            return Ok(());
        }
        let diff = self.max_step - step;
        if diff >= 64 {
            return Err(CryptoError::ReplayAttackDetected(step));
        }
        if (self.bitmap & (1u64 << diff)) != 0 {
            return Err(CryptoError::ReplayAttackDetected(step));
        }
        Ok(())
    }

    /// Фиксирует успешно расшифрованный и аутентифицированный шаг `step` в битовой маске окна.
    pub(super) fn record_step(&mut self, step: u64) {
        if step > self.max_step {
            let shift = step - self.max_step;
            if shift >= 64 {
                self.bitmap = 1;
            } else {
                self.bitmap = (self.bitmap << shift) | 1;
            }
            self.max_step = step;
        } else {
            let diff = self.max_step - step;
            if diff < 64 {
                self.bitmap |= 1u64 << diff;
            }
        }
    }
}

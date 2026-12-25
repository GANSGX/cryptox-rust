//! Восстановления журнала из копии.
//!
//! После восстановления часть журнала потеряна, и доказать связь с ней сервер не может. Этим же
//! прикрылся бы и взломанный сервер, поэтому каждое восстановление записано в подписанном
//! заголовке, а устройство принимает его только с такими условиями:
//!
//! - прежние восстановления остаются в списке, у всех людей он один и тот же;
//! - новое случилось позже, чем устройство последний раз видело журнал целым;
//! - между двумя восстановлениями проходит `MIN_RESTORE_GAP_MS`: иначе сервер разводил бы людей
//!   по разным журналам новым «восстановлением» перед каждой их сверкой;
//! - пропасть могло только недавнее, все остальное сервер доказывает как обычно.
//!
//! Ключи, подтвержденные до восстановления, приложение после него подтверждает заново: подмену
//! могли сделать в той части журнала, которая потом «пропала».

use crate::KeyLogError;
use cryptox_proto::{KeyLogHeadProto, KeyLogRestoreProto, KeyLogViewProto};

const HOUR_MS: u64 = 60 * 60 * 1_000;

/// Поколение журнала, который ни разу не восстанавливали.
pub const FIRST_GENERATION: u64 = 1;
/// Больше двух `CLOCK_SLACK_MS`: иначе в запас на часы поместилось бы лишнее восстановление.
pub const MIN_RESTORE_GAP_MS: u64 = 48 * HOUR_MS;
/// На столько могут ошибаться часы устройства, например из-за неверного часового пояса.
pub const CLOCK_SLACK_MS: u64 = 12 * HOUR_MS;
/// Состояние журнала, которое устройство видело раньше, пропасть не может. Помнятся не все
/// состояния подряд, поэтому для отдельной записи срок выходит от 30 до 45 дней.
pub const MAX_LOSS_MS: u64 = 30 * 24 * HOUR_MS;

/// Проверяет список восстановлений сам по себе.
pub fn verify_restores(head: &KeyLogHeadProto, now_ms: u64) -> Result<(), KeyLogError> {
    let (mut generation, mut kept) = (FIRST_GENERATION, 1);
    for restore in &head.restores {
        let earliest = if generation == FIRST_GENERATION {
            generation + 1
        } else {
            generation.saturating_add(MIN_RESTORE_GAP_MS)
        };
        let is_possible = restore.generation >= earliest
            && restore.kept_size >= kept
            && restore.kept_size <= head.size;
        if !is_possible {
            return Err(KeyLogError::Rewritten);
        }
        (generation, kept) = (restore.generation, restore.kept_size);
    }
    let is_from_future =
        !head.restores.is_empty() && generation > now_ms.saturating_add(CLOCK_SLACK_MS);
    if head.generation == generation && !is_from_future {
        Ok(())
    } else {
        Err(KeyLogError::Rewritten)
    }
}

/// Восстановления, которых в `known` еще не было. Ошибка, если список переписан.
pub fn new_restores<'a>(
    known: &[KeyLogRestoreProto],
    offered: &'a [KeyLogRestoreProto],
) -> Result<&'a [KeyLogRestoreProto], KeyLogError> {
    offered.strip_prefix(known).ok_or(KeyLogError::Rewritten)
}

pub(crate) fn is_known_generation(restores: &[KeyLogRestoreProto], generation: u64) -> bool {
    generation == FIRST_GENERATION || restores.iter().any(|r| r.generation == generation)
}

/// Осталось ли это состояние в журнале после всех восстановлений.
pub(crate) fn survived(restores: &[KeyLogRestoreProto], view: &KeyLogViewProto) -> bool {
    restores
        .iter()
        .find(|restore| restore.generation > view.generation)
        .is_none_or(|restore| view.size <= restore.kept_size)
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOUR: u64 = 3_600_000;
    const NOW: u64 = 1_790_000_000_000;

    /// Заголовок журнала из ста записей. `restores`: когда восстановили и сколько записей осталось.
    fn check(generation: u64, restores: &[(u64, u64)]) -> Result<(), KeyLogError> {
        let head = KeyLogHeadProto {
            size: 100,
            generation,
            restores: restores
                .iter()
                .map(|&(generation, kept_size)| KeyLogRestoreProto {
                    generation,
                    kept_size,
                })
                .collect(),
            ..KeyLogHeadProto::default()
        };
        verify_restores(&head, NOW)
    }

    #[test]
    fn possible_restores_are_accepted() {
        assert_eq!(check(1, &[]), Ok(()));
        assert_eq!(check(NOW, &[(NOW, 1)]), Ok(()));
        // Первое восстановление журнала ждать не обязано
        assert_eq!(check(2, &[(2, 100)]), Ok(()));
        let gap = 48 * HOUR;
        assert_eq!(check(NOW, &[(NOW - gap, 40), (NOW, 40)]), Ok(()));
        // Часы сервера спешат в пределах допустимого
        assert_eq!(check(NOW + 12 * HOUR, &[(NOW + 12 * HOUR, 5)]), Ok(()));
    }

    #[test]
    fn impossible_restores_are_refused() {
        let gap = 48 * HOUR;
        for (generation, restores) in [
            (2, vec![]),
            (NOW, vec![(NOW - 1, 50)]),
            (1, vec![(1, 50)]),
            // Чаще, чем раз в двое суток
            (NOW, vec![(NOW - gap + 1, 40), (NOW, 40)]),
            // Записей осталось больше, чем было, меньше, чем уцелело раньше, или ни одной
            (NOW, vec![(NOW, 101)]),
            (NOW, vec![(NOW - gap, 40), (NOW, 39)]),
            (NOW, vec![(NOW, 0)]),
            (NOW + 12 * HOUR + 1, vec![(NOW + 12 * HOUR + 1, 5)]),
        ] {
            let outcome = check(generation, &restores);
            assert_eq!(outcome, Err(KeyLogError::Rewritten), "{restores:?}");
        }
    }

    #[test]
    fn only_records_from_the_lost_tail_disappear() {
        let restore = |generation, kept_size| KeyLogRestoreProto {
            generation,
            kept_size,
        };
        let restores = [restore(10, 40), restore(20, 60)];
        let is_kept = |generation, size| {
            let view = KeyLogViewProto {
                generation,
                size,
                ..KeyLogViewProto::default()
            };
            survived(&restores, &view)
        };
        assert!(is_kept(1, 40) && !is_kept(1, 41));
        assert!(is_kept(10, 60) && !is_kept(10, 61));
        assert!(is_kept(20, 1_000));
        assert!(is_known_generation(&restores, 1) && is_known_generation(&restores, 20));
        assert!(!is_known_generation(&restores, 15));
    }
}

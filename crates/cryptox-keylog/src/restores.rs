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

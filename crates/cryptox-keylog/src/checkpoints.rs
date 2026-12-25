//! Какие состояния журнала помнит устройство и как давно оно их знает.

use crate::restores::survived;
use cryptox_proto::{KeyLogCheckpointProto, KeyLogRestoreProto};

/// Недавние состояния помнятся часто, давние редко: за год их набирается около трех десятков.
/// Поэтому запись старше `MAX_LOSS_MS` пропустит только тот промежуток, что в полтора раза длиннее.
const MIN_CHECKPOINT_GAP_MS: u64 = 60 * 60 * 1_000;

/// Убирает состояние, если промежуток без него не больше половины возраста следующего.
pub fn thin_out(checkpoints: &mut Vec<KeyLogCheckpointProto>, now_ms: u64) {
    let mut at = checkpoints.len().saturating_sub(1);
    while at > 1 {
        at -= 1;
        let (before, after) = (
            checkpoints[at - 1].seen_at_ms,
            checkpoints[at + 1].seen_at_ms,
        );
        let allowed = (now_ms.saturating_sub(after) / 2).max(MIN_CHECKPOINT_GAP_MS);
        if after.saturating_sub(before) <= allowed {
            checkpoints.remove(at);
        }
    }
}

/// Добавляет состояния, которые видело другое устройство аккаунта, и берет самое раннее время.
pub fn adopt(
    known: &mut Vec<KeyLogCheckpointProto>,
    others: &[KeyLogCheckpointProto],
    restores: &[KeyLogRestoreProto],
    now_ms: u64,
) {
    for other in others {
        if let Some(same) = known.iter_mut().find(|c| c.view == other.view) {
            same.seen_at_ms = same.seen_at_ms.min(other.seen_at_ms);
            continue;
        }
        let view = other.view.as_ref();
        if view.is_some_and(|view| survived(restores, view)) {
            known.push(other.clone());
        }
    }
    known.sort_by_key(|checkpoint| {
        let view = checkpoint.view.as_ref();
        view.map_or((0, 0), |view| (view.generation, view.size))
    });
    // Кто видел большее состояние, тот знает и все, что было до него. Иначе устройство, которому
    // сервер поздно показал старый журнал, омолодило бы давно известные записи
    let mut seen_at_ms = u64::MAX;
    for checkpoint in known.iter_mut().rev() {
        seen_at_ms = seen_at_ms.min(checkpoint.seen_at_ms);
        checkpoint.seen_at_ms = seen_at_ms;
    }
    thin_out(known, now_ms);
}

#[cfg(test)]
mod tests {
    use super::*;
    use cryptox_proto::KeyLogViewProto;

    const DAY: u64 = 24 * 60 * 60 * 1_000;

    fn seen(size: u64, day: u64) -> KeyLogCheckpointProto {
        KeyLogCheckpointProto {
            view: Some(KeyLogViewProto {
                size,
                ..KeyLogViewProto::default()
            }),
            seen_at_ms: day * DAY,
        }
    }

    /// Одно устройство узнало о пяти записях в первый день, другому на сороковой показали две.
    #[test]
    fn a_late_look_at_an_old_log_does_not_make_records_younger() {
        for (known, others) in [
            (vec![seen(5, 1), seen(6, 50)], [seen(2, 40)]),
            (vec![seen(2, 40), seen(6, 50)], [seen(5, 1)]),
        ] {
            let mut known = known;
            adopt(&mut known, &others, &[], 50 * DAY);
            let ages: Vec<u64> = known.iter().map(|c| c.seen_at_ms / DAY).collect();
            assert!(ages.is_sorted(), "{ages:?}");
            let five = known.iter().find(|c| c.view == seen(5, 1).view);
            assert_eq!(five.map(|c| c.seen_at_ms), Some(DAY));
        }
    }
}

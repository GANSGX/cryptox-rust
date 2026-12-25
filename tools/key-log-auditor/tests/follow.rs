//! Контролёр проходит честный журнал и замечает переписанный.

#![allow(clippy::unwrap_used)]

use cryptox_e2ee::AccountKeys;
use cryptox_keylog::KeyLogError;
use cryptox_proto::TenantId;
use cryptox_storage::EncryptedStorageEngine;
use key_log_auditor::{AuditError, follow};
use key_log_svc::{KeyLog, KeyLogKeys, record_restore};
use std::{path::Path, sync::Arc};

const NOW: u64 = 1_790_000_000_000;

fn tenant() -> TenantId {
    TenantId::from_parts(NOW, [7; 10])
}

fn open(path: &Path, restored_at: Option<u64>) -> KeyLog {
    let storage = Arc::new(EncryptedStorageEngine::open_or_create(path, &[9; 32], 64).unwrap());
    if let Some(now) = restored_at {
        record_restore(&storage, tenant(), None, now).unwrap();
    }
    let keys = KeyLogKeys {
        signing: [1; 32].into(),
        vrf: [2; 32].into(),
    };
    KeyLog::open(storage, tenant(), keys, NOW).unwrap()
}

fn add(log: &KeyLog, count: usize) {
    for n in 0..count {
        let keys = AccountKeys::generate(tenant(), &format!("user{n}"), NOW).unwrap();
        log.publish(&[keys.public().clone()], NOW).unwrap();
    }
}

fn run(log: &KeyLog, state: &Path, accepted: Option<u64>) -> Result<u64, AuditError> {
    follow(state, accepted, |epoch| {
        log.audit(epoch, 8)
            .map_err(|e| AuditError::Unavailable(e.to_string()))
    })
}

#[test]
fn every_entry_is_followed_and_a_rewritten_log_is_exposed() {
    let dir = tempfile::tempdir().unwrap();
    let state = dir.path().join("checked.log");
    let log = open(&dir.path().join("honest.redb"), None);
    add(&log, 20);
    assert_eq!(run(&log, &state, None).unwrap(), 21);
    assert_eq!(run(&log, &state, None).unwrap(), 21, "ничего нового");
    add(&log, 30);
    // Связь оборвалась посередине: проверенное не теряется
    let mut replies = 0;
    let broken = follow(&state, None, |epoch| {
        replies += 1;
        if replies > 2 {
            return Err(AuditError::Unavailable("обрыв".to_string()));
        }
        log.audit(epoch, 8)
            .map_err(|e| AuditError::Unavailable(e.to_string()))
    });
    assert!(matches!(broken, Err(AuditError::Unavailable(_))));
    let mut first_asked = None;
    let size = follow(&state, None, |epoch| {
        first_asked.get_or_insert(epoch);
        log.audit(epoch, 8)
            .map_err(|e| AuditError::Unavailable(e.to_string()))
    });
    assert_eq!(size.unwrap(), log.size());
    assert_eq!(first_asked, Some(20 + 2 * 8));

    let forged = open(&dir.path().join("forged.redb"), None);
    add(&forged, 60);
    let outcome = run(&forged, &state, None);
    assert!(
        matches!(outcome, Err(AuditError::Violation(KeyLogError::Rewritten))),
        "{outcome:?}"
    );

    // Журнал укоротили
    let short = open(&dir.path().join("short.redb"), None);
    assert!(matches!(
        run(&short, &state, None),
        Err(AuditError::Violation(KeyLogError::Rewritten))
    ));

    // Восстановлением чужой журнал не прикрыть
    drop(forged);
    let forged = open(&dir.path().join("forged.redb"), Some(NOW));
    let kept = std::fs::read(&state).unwrap();
    assert!(matches!(
        run(&forged, &state, Some(NOW)),
        Err(AuditError::Violation(KeyLogError::Rewritten))
    ));
    std::fs::write(&state, kept).unwrap();
}

#[test]
fn a_restore_is_reported_and_followed_from_the_kept_part() {
    let dir = tempfile::tempdir().unwrap();
    let (live, copy) = (dir.path().join("live.redb"), dir.path().join("copy.redb"));
    let state = dir.path().join("checked.log");
    add(&open(&live, None), 20);
    std::fs::copy(&live, &copy).unwrap();
    let log = open(&live, None);
    add(&log, 10);
    assert_eq!(run(&log, &state, None).unwrap(), 31);

    let restored = open(&copy, Some(NOW));
    add(&restored, 3);
    let outcome = run(&restored, &state, None);
    assert!(
        matches!(
            outcome,
            Err(AuditError::NewGeneration {
                offered: NOW,
                lost: 10
            })
        ),
        "{outcome:?}"
    );
    assert_eq!(run(&restored, &state, Some(NOW)).unwrap(), 24);
    assert_eq!(run(&restored, &state, None).unwrap(), 24);
    assert!(run(&log, &state, None).is_err(), "назад дороги нет");
}

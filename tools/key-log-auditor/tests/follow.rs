//! Контролёр проходит честный журнал и замечает переписанный.

#![allow(clippy::unwrap_used)]

use cryptox_e2ee::AccountKeys;
use cryptox_keylog::KeyLogError;
use cryptox_proto::TenantId;
use cryptox_storage::EncryptedStorageEngine;
use key_log_auditor::{AuditError, follow};
use key_log_svc::{KeyLog, KeyLogKeys, start_new_generation};
use std::{path::Path, sync::Arc};

const NOW: u64 = 1_790_000_000_000;

fn tenant() -> TenantId {
    TenantId::from_parts(NOW, [7; 10])
}

fn open(path: &Path, generation: Option<u64>) -> KeyLog {
    let storage = Arc::new(EncryptedStorageEngine::open_or_create(path, &[9; 32], 64).unwrap());
    if let Some(generation) = generation {
        start_new_generation(&storage, tenant(), generation).unwrap();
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

    // Новое поколение не проходит молча
    let restored = open(&dir.path().join("restored.redb"), Some(5));
    add(&restored, 3);
    assert!(matches!(
        run(&restored, &state, None),
        Err(AuditError::NewGeneration {
            known: 1,
            offered: 5
        })
    ));
    assert_eq!(run(&restored, &state, Some(5)).unwrap(), 4);
    assert!(run(&log, &state, None).is_err(), "назад дороги нет");
}

//! Восстановление из копии: честное принимается, а притворным подмену ключей не скрыть.

#![allow(clippy::unwrap_used)]

use cryptox_e2ee::AccountKeys;
use cryptox_keylog::{KeyLogError, KeyLogWatcher, MIN_RESTORE_GAP_MS, Subject};
use cryptox_proto::{KeyLogProofProto, PublicKeyBundle, TenantId};
use cryptox_storage::EncryptedStorageEngine;
use key_log_svc::{KeyLog, KeyLogKeys, ProofRequest, record_restore};
use std::{path::Path, sync::Arc};

const NOW: u64 = 1_790_000_000_000;
const HOUR: u64 = 3_600_000;
const DAY: u64 = 24 * HOUR;

fn tenant() -> TenantId {
    TenantId::from_parts(NOW, [7; 10])
}

/// Открывает базу. `restored_at`: перед этим записывает восстановление.
fn open(path: &Path, restored_at: Option<u64>) -> KeyLog {
    let storage = Arc::new(EncryptedStorageEngine::open_or_create(path, &[9; 32], 64).unwrap());
    if let Some(now) = restored_at {
        record_restore(&storage, tenant(), now).unwrap();
    }
    let keys = KeyLogKeys {
        signing: [1; 32].into(),
        vrf: [2; 32].into(),
    };
    KeyLog::open(storage, tenant(), keys, NOW).unwrap()
}

fn person(name: &str) -> AccountKeys {
    AccountKeys::generate(tenant(), name, NOW).unwrap()
}

fn add(log: &KeyLog, names: &[&str]) {
    for name in names {
        log.publish(&[person(name).public().clone()], NOW).unwrap();
    }
}

fn request(watcher: &KeyLogWatcher, peer_size: u64) -> ProofRequest {
    ProofRequest {
        known: watcher.known(),
        peer_size,
    }
}

fn state(log: &KeyLog, watcher: &KeyLogWatcher, peer_size: u64) -> KeyLogProofProto {
    log.prove_state(&request(watcher, peer_size)).unwrap()
}

/// Устройство проверяет, что ключи человека записаны в журнал.
fn see(
    log: &KeyLog,
    watcher: &mut KeyLogWatcher,
    keys: &PublicKeyBundle,
    now: u64,
) -> Result<(), KeyLogError> {
    let proof = log.prove_current(keys, &request(watcher, 0));
    watcher.check(&Subject::Peer(keys), &proof.unwrap().unwrap(), now)
}

/// Сверяет журнал с тем, который видел собеседник.
fn compare(
    log: &KeyLog,
    me: &mut KeyLogWatcher,
    peer: &KeyLogWatcher,
    now: u64,
) -> Result<(), KeyLogError> {
    let theirs = peer.view();
    let proof = state(log, me, theirs.size);
    me.compare(&theirs, &proof, now)
}

#[test]
fn an_honest_restore_is_accepted_and_loses_only_recent_records() {
    let dir = tempfile::tempdir().unwrap();
    let (live, copy) = (dir.path().join("live.redb"), dir.path().join("copy.redb"));
    let anna = person("anna");
    let (mut early, mut late) = (KeyLogWatcher::default(), KeyLogWatcher::default());
    {
        let log = open(&live, None);
        log.publish(&[anna.public().clone()], NOW).unwrap();
        see(&log, &mut early, anna.public(), NOW).unwrap();
        see(&log, &mut late, anna.public(), NOW).unwrap();
    }
    std::fs::copy(&live, &copy).unwrap();
    {
        let log = open(&live, None);
        add(&log, &["boris"]);
        see(&log, &mut late, anna.public(), NOW + DAY).unwrap();
    }
    // Без записи о восстановлении укороченный журнал не проходит
    let silent = open(&copy, None);
    assert_eq!(
        see(&silent, &mut late, anna.public(), NOW + DAY),
        Err(KeyLogError::Rewritten)
    );
    drop(silent);

    let restored_at = NOW + DAY + HOUR;
    let lost = late.view();
    let log = open(&copy, Some(restored_at));
    add(&log, &["vera"]);
    see(&log, &mut late, anna.public(), restored_at).unwrap();
    see(&log, &mut early, anna.public(), restored_at).unwrap();
    // Сообщение, написанное до потери базы, чат не закрывает
    assert!(!late.needs_comparison(&lost));
    early
        .compare(&lost, &state(&log, &early, lost.size), restored_at)
        .unwrap();
    compare(&log, &mut late, &early, restored_at).unwrap();
}

#[test]
fn a_restore_cannot_hide_a_rewritten_past() {
    let dir = tempfile::tempdir().unwrap();
    let (live, forged) = (dir.path().join("live.redb"), dir.path().join("forged.redb"));
    let (anna, boris) = (person("anna"), person("boris"));
    let log = open(&live, None);
    log.publish(&[anna.public().clone()], NOW).unwrap();
    let mut device = KeyLogWatcher::default();
    see(&log, &mut device, anna.public(), NOW).unwrap();

    // Общая часть другая: сохранено столько же записей, но не тех
    {
        let other = open(&forged, None);
        other.publish(&[boris.public().clone()], NOW).unwrap();
        other.publish(&[anna.public().clone()], NOW).unwrap();
    }
    let other = open(&forged, Some(NOW + DAY));
    assert!(see(&other, &mut device, anna.public(), NOW + DAY).is_err());

    // Записи, которые устройство видело давно, пропасть не могли
    let empty = dir.path().join("empty.redb");
    drop(open(&empty, None));
    let much_later = NOW + 40 * DAY;
    let emptied = open(&empty, Some(much_later));
    emptied.publish(&[anna.public().clone()], NOW).unwrap();
    let mut recent = KeyLogWatcher::resume(device.memory().clone());
    assert!(see(&emptied, &mut device, anna.public(), much_later).is_err());
    // Восстановление, которое случилось раньше, чем журнал видели целым
    see(&log, &mut recent, anna.public(), much_later + DAY).unwrap();
    assert!(see(&emptied, &mut recent, anna.public(), much_later + DAY).is_err());
}

#[test]
fn restores_cannot_follow_one_another_or_come_from_the_future() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("log.redb");
    let anna = person("anna");
    open(&path, None)
        .publish(&[anna.public().clone()], NOW)
        .unwrap();
    let mut device = KeyLogWatcher::default();
    see(&open(&path, Some(NOW)), &mut device, anna.public(), NOW).unwrap();

    // Второе восстановление через час записывается на срок, раньше которого его не примут
    let storage = Arc::new(EncryptedStorageEngine::open_or_create(&path, &[9; 32], 64).unwrap());
    let accepted_from = record_restore(&storage, tenant(), NOW + HOUR).unwrap();
    assert_eq!(accepted_from, NOW + MIN_RESTORE_GAP_MS);
    drop(storage);
    let log = open(&path, None);
    assert!(see(&log, &mut device, anna.public(), NOW + HOUR).is_err());
    see(&log, &mut device, anna.public(), accepted_from).unwrap();
}

/// Сервер показывает Анне поддельный ключ Бориса, а Вере и самому Борису настоящий, и перед
/// каждой сверкой объявляет новое восстановление.
#[test]
fn a_forked_log_is_exposed_by_the_first_comparison() {
    let dir = tempfile::tempdir().unwrap();
    let (honest, forked) = (
        dir.path().join("honest.redb"),
        dir.path().join("forked.redb"),
    );
    let (vera, boris, fake) = (person("vera"), person("boris"), person("boris"));
    let (mut anna_sees, mut vera_sees) = (KeyLogWatcher::default(), KeyLogWatcher::default());
    {
        let (one, two) = (open(&honest, None), open(&forked, None));
        for log in [&one, &two] {
            log.publish(&[vera.public().clone()], NOW).unwrap();
        }
        see(&one, &mut anna_sees, vera.public(), NOW).unwrap();
        see(&one, &mut vera_sees, vera.public(), NOW).unwrap();
        one.publish(&[boris.public().clone()], NOW).unwrap();
        two.publish(&[fake.public().clone()], NOW).unwrap();
        see(&one, &mut vera_sees, boris.public(), NOW).unwrap();
    }
    // Для Анны это выглядит обычным восстановлением
    let log = open(&forked, Some(NOW + HOUR));
    see(&log, &mut anna_sees, fake.public(), NOW + HOUR).unwrap();

    // Анна написала Вере. Какой бы журнал сервер ни показал, сверка не проходит
    let now = NOW + 2 * HOUR;
    let exposed = |log: &KeyLog| {
        let mut vera = KeyLogWatcher::resume(vera_sees.memory().clone());
        let mut anna = KeyLogWatcher::resume(anna_sees.memory().clone());
        compare(log, &mut vera, &anna_sees, now).is_err()
            && compare(log, &mut anna, &vera_sees, now).is_err()
    };
    assert!(
        exposed(&open(&honest, None)),
        "восстановление скрыто от Веры"
    );
    assert!(exposed(&log), "Вере показан журнал Анны");
    drop(log);
    let storage = |path: &Path| EncryptedStorageEngine::open_or_create(path, &[9; 32], 64).unwrap();
    for restored_at in [NOW + HOUR, NOW + HOUR + 1] {
        let copy = dir.path().join(format!("{restored_at}.redb"));
        std::fs::copy(&honest, &copy).unwrap();
        record_restore(&storage(&copy), tenant(), restored_at).unwrap();
        assert!(exposed(&open(&copy, None)), "то же восстановление у Веры");
        record_restore(&storage(&copy), tenant(), restored_at + 1).unwrap();
        assert!(exposed(&open(&copy, None)), "и еще одно следом");
    }
}

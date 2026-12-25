//! Восстановление из копии: честное принимается, а притворным подмену ключей не скрыть.

#![allow(clippy::unwrap_used)]

use cryptox_e2ee::AccountKeys;
use cryptox_keylog::{KeyLogError, KeyLogWatcher, MIN_RESTORE_GAP_MS, Subject};
use cryptox_proto::{KeyLogProofProto, PublicKeyBundle, TenantId};
use cryptox_storage::EncryptedStorageEngine;
use key_log_svc::{
    KeyLog, KeyLogKeys, LogServiceError, ProofRequest, RestoreHistory, record_restore,
};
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
        record_restore(&storage, tenant(), None, now).unwrap();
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
    let accepted_from = record_restore(&storage, tenant(), None, NOW + HOUR)
        .unwrap()
        .accepted_from_ms;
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
        record_restore(&storage(&copy), tenant(), None, restored_at).unwrap();
        assert!(exposed(&open(&copy, None)), "то же восстановление у Веры");
        record_restore(&storage(&copy), tenant(), None, restored_at + 1).unwrap();
        assert!(exposed(&open(&copy, None)), "и еще одно следом");
    }
}

/// Сервер показал Анне поддельный ключ, а потом объявил всем одно и то же восстановление. Сверки
/// с другими людьми после этого проходят, поэтому ключ приложение подтверждает заново.
#[test]
fn a_key_forged_before_a_common_restore_is_not_confirmed_after_it() {
    let dir = tempfile::tempdir().unwrap();
    let path = |name: &str| dir.path().join(name);
    let (vera, boris, fake) = (person("vera"), person("boris"), person("boris"));
    let mut anna_sees = KeyLogWatcher::default();
    open(&path("base"), None)
        .publish(&[vera.public().clone()], NOW)
        .unwrap();
    std::fs::copy(path("base"), path("forked")).unwrap();
    {
        let forked = open(&path("forked"), None);
        forked.publish(&[fake.public().clone()], NOW).unwrap();
        see(&forked, &mut anna_sees, fake.public(), NOW).unwrap();
    }
    let before = anna_sees.generation();

    let now = NOW + HOUR;
    let log = open(&path("base"), Some(now));
    log.publish(&[boris.public().clone()], now).unwrap();
    see(&log, &mut anna_sees, vera.public(), now).unwrap();
    // По этой перемене приложение и узнает, что пора проверить ключи всех собеседников
    assert_ne!(anna_sees.generation(), before);
    let proof = log.prove_current(boris.public(), &request(&anna_sees, 0));
    let mut again = KeyLogWatcher::resume(anna_sees.memory().clone());
    assert_eq!(
        again.check(&Subject::Peer(fake.public()), &proof.unwrap().unwrap(), now),
        Err(KeyLogError::KeysMismatch)
    );
}

#[test]
fn records_known_for_long_cannot_be_lost_even_if_the_log_was_quiet() {
    let dir = tempfile::tempdir().unwrap();
    let (live, copy) = (dir.path().join("live"), dir.path().join("copy"));
    let anna = person("anna");
    add(&open(&live, None), &["vera"]);
    std::fs::copy(&live, &copy).unwrap();
    let log = open(&live, None);
    log.publish(&[anna.public().clone()], NOW).unwrap();
    let (mut daily, mut young) = (KeyLogWatcher::default(), KeyLogWatcher::default());
    for day in 0..=40 {
        see(&log, &mut daily, anna.public(), NOW + day * DAY).unwrap();
    }
    // Новое устройство узнает возраст записей от старого
    see(&log, &mut young, anna.public(), NOW + 40 * DAY).unwrap();
    young.absorb(daily.memory().clone()).unwrap();
    drop(log);

    let restored_at = NOW + 40 * DAY + HOUR;
    let restored = open(&copy, Some(restored_at));
    add(&restored, &["boris"]);
    for mut device in [daily, young] {
        let proof = state(&restored, &device, 0);
        let mine = device.view();
        assert_eq!(
            device.compare(&mine, &proof, restored_at),
            Err(KeyLogError::Rewritten)
        );
    }
}

#[test]
fn an_audit_step_cannot_come_from_a_log_that_was_lost() {
    let dir = tempfile::tempdir().unwrap();
    let anna = person("anna");
    let path = dir.path().join("log");
    open(&path, None)
        .publish(&[anna.public().clone()], NOW)
        .unwrap();
    let alien = open(&dir.path().join("alien"), None);
    add(&alien, &["x1", "x2", "x3", "x4", "x5"]);

    let mut device = KeyLogWatcher::default();
    let log = open(&path, Some(NOW + HOUR));
    add(&log, &["vera"]);
    see(&log, &mut device, anna.public(), NOW + HOUR).unwrap();
    let step = |log: &KeyLog| device.check_audit(1, &log.audit(1, 1).unwrap());
    assert_eq!(step(&alien), Err(KeyLogError::Rewritten));
    assert_eq!(step(&log), Ok(device.view()));
}

/// Владелец восстановил базу, а через неделю снова взял ту же старую копию.
#[test]
fn one_copy_can_be_restored_twice_but_an_older_one_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let path = |name: &str| dir.path().join(name);
    let storage =
        |name: &str| EncryptedStorageEngine::open_or_create(path(name), &[9; 32], 64).unwrap();
    let anna = person("anna");
    add(&open(&path("copy"), None), &["vera"]);
    std::fs::copy(path("copy"), path("older")).unwrap();
    open(&path("copy"), None)
        .publish(&[anna.public().clone()], NOW)
        .unwrap();

    let mut device = KeyLogWatcher::default();
    let mut remembered: Option<RestoreHistory> = None;
    for (name, now) in [("first", NOW + DAY), ("second", NOW + 8 * DAY)] {
        std::fs::copy(path("copy"), path(name)).unwrap();
        let done = record_restore(&storage(name), tenant(), remembered.as_ref(), now).unwrap();
        assert_eq!(done.accepted_from_ms, now);
        // Между восстановлениями список лежит в файле
        let raw = done.history.unwrap().to_bytes();
        remembered = Some(RestoreHistory::from_bytes(&raw).unwrap());
        assert!(RestoreHistory::from_bytes(&raw[..raw.len() - 1]).is_err());
        see(&open(&path(name), None), &mut device, anna.public(), now).unwrap();
    }

    let later = NOW + 20 * DAY;
    let refused = record_restore(&storage("older"), tenant(), remembered.as_ref(), later);
    assert!(matches!(refused, Err(LogServiceError::OlderThanRestored)));
    // Список другого журнала к этой базе не относится
    let mut raw = remembered.unwrap().to_bytes();
    raw[0] ^= 1;
    let alien = RestoreHistory::from_bytes(&raw).unwrap();
    assert!(record_restore(&storage("older"), tenant(), Some(&alien), later).is_ok());
}

//! Журнал ключей: честный сервер проходит проверки, нечестный попадается.

#![allow(clippy::unwrap_used)]

use cryptox_e2ee::AccountKeys;
use cryptox_keylog::{AuditedLog, KeyLogError, KeyLogWatcher, Subject, verify_audit};
use cryptox_proto::{KeyLogProofProto, PublicKeyBundle, TenantId};
use cryptox_storage::EncryptedStorageEngine;
use key_log_svc::{KeyLog, KeyLogKeys, ProofRequest, start_new_generation};
use std::{path::Path, sync::Arc};

const NOW: u64 = 1_790_000_000_000;

fn tenant() -> TenantId {
    TenantId::from_parts(NOW, [7; 10])
}

fn open_storage(path: &Path) -> Arc<EncryptedStorageEngine> {
    Arc::new(EncryptedStorageEngine::open_or_create(path, &[9; 32], 64).unwrap())
}

fn open_on(storage: Arc<EncryptedStorageEngine>) -> KeyLog {
    let keys = KeyLogKeys {
        signing: [1; 32].into(),
        vrf: [2; 32].into(),
    };
    KeyLog::open(storage, tenant(), keys, NOW).unwrap()
}

fn person(name: &str) -> AccountKeys {
    AccountKeys::generate(tenant(), name, NOW).unwrap()
}

fn seen_by(watcher: &KeyLogWatcher) -> ProofRequest {
    ProofRequest {
        known_size: watcher.view().size,
        peer_size: 0,
    }
}

fn versions(keys: &AccountKeys) -> Vec<PublicKeyBundle> {
    keys.chain().versions().cloned().collect()
}

fn check_peer(
    log: &KeyLog,
    watcher: &mut KeyLogWatcher,
    keys: &PublicKeyBundle,
) -> KeyLogProofProto {
    let proof = log.prove_current(keys, seen_by(watcher)).unwrap().unwrap();
    watcher.check(&Subject::Peer(keys), &proof).unwrap();
    proof
}

#[test]
fn honest_log_passes_every_check_and_survives_a_restart() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("log.redb");
    let (anna, boris) = (person("anna"), person("boris"));
    let mut device = KeyLogWatcher::default();
    {
        let log = open_on(open_storage(&path));
        assert!(
            log.prove_current(anna.public(), ProofRequest::default())
                .unwrap()
                .is_none()
        );
        log.publish(&[anna.public().clone()], NOW).unwrap();
        check_peer(&log, &mut device, anna.public());
        log.publish(&[boris.public().clone()], NOW + 1).unwrap();
        // Повтор ничего не добавляет
        let size = log.size();
        log.publish(&[boris.public().clone()], NOW + 2).unwrap();
        assert_eq!(log.size(), size);
        check_peer(&log, &mut device, boris.public());
    }
    let log = open_on(open_storage(&path));
    let anna = anna.rotate().unwrap();
    log.publish(&[anna.public().clone()], NOW + 3).unwrap();
    check_peer(&log, &mut device, anna.public());

    let mut own = KeyLogWatcher::resume(device.memory().clone());
    let proof = log
        .prove_history(anna.public(), seen_by(&own))
        .unwrap()
        .unwrap();
    own.check(&Subject::Owner(&versions(&anna)), &proof)
        .unwrap();
}

#[test]
fn replaced_keys_are_noticed_by_the_peer_and_by_the_owner() {
    let dir = tempfile::tempdir().unwrap();
    let log = open_on(open_storage(&dir.path().join("log.redb")));
    let (anna, fake) = (person("anna"), person("anna"));
    log.publish(&[anna.public().clone()], NOW).unwrap();

    // Подмена мимо журнала: доказательство есть только для настоящих ключей
    let proof = log
        .prove_current(anna.public(), ProofRequest::default())
        .unwrap()
        .unwrap();
    let mut peer = KeyLogWatcher::default();
    assert_eq!(
        peer.check(&Subject::Peer(fake.public()), &proof),
        Err(KeyLogError::KeysMismatch)
    );

    // Подмена через журнал: ее видит сама Анна
    log.publish(&[fake.public().clone()], NOW).unwrap();
    let mut owner = KeyLogWatcher::default();
    let proof = log
        .prove_history(fake.public(), ProofRequest::default())
        .unwrap()
        .unwrap();
    assert_eq!(
        owner.check(&Subject::Owner(&versions(&anna)), &proof),
        Err(KeyLogError::KeysMismatch)
    );
}

#[test]
fn a_second_version_of_the_log_is_exposed() {
    let dir = tempfile::tempdir().unwrap();
    // Две базы с одними ключами: сервер показывает людям разные журналы
    let one = open_on(open_storage(&dir.path().join("one.redb")));
    let two = open_on(open_storage(&dir.path().join("two.redb")));
    let (anna, boris, vera) = (person("anna"), person("boris"), person("vera"));
    let (mut for_anna, mut for_boris) = (KeyLogWatcher::default(), KeyLogWatcher::default());
    for log in [&one, &two] {
        log.publish(&[anna.public().clone()], NOW).unwrap();
    }
    two.publish(&[person("boris").public().clone()], NOW)
        .unwrap();
    one.publish(&[boris.public().clone()], NOW).unwrap();
    check_peer(&one, &mut for_anna, anna.public());
    check_peer(&two, &mut for_boris, anna.public());

    // Одинаковый размер, разные корни
    let theirs = for_boris.view();
    assert!(for_anna.needs_comparison(&theirs));
    let compared = |log: &KeyLog, me: &mut KeyLogWatcher| {
        let request = ProofRequest {
            known_size: me.view().size,
            peer_size: theirs.size,
        };
        me.compare(&theirs, &log.prove_state(request).unwrap())
    };
    assert_eq!(compared(&one, &mut for_anna), Err(KeyLogError::Rewritten));
    // И когда журнал ушел вперед
    one.publish(&[vera.public().clone()], NOW).unwrap();
    assert_eq!(compared(&one, &mut for_anna), Err(KeyLogError::Rewritten));
    // Перейти со своего журнала на чужой тоже нельзя
    two.publish(&[vera.public().clone()], NOW).unwrap();
    let proof = two.prove_state(seen_by(&for_anna)).unwrap();
    assert!(for_anna.compare(&theirs, &proof).is_err());

    // Два устройства одного человека запомнили разные журналы
    let mut merged = KeyLogWatcher::resume(for_anna.memory().clone());
    let other = merged.absorb(for_boris.memory().clone()).unwrap().unwrap();
    let request = ProofRequest {
        known_size: merged.view().size,
        peer_size: other.size,
    };
    let proof = one.prove_state(request).unwrap();
    assert_eq!(merged.compare(&other, &proof), Err(KeyLogError::Rewritten));

    // Собеседник с тем же журналом проходит, даже если он отстал или опередил
    let mut late = KeyLogWatcher::default();
    check_peer(&two, &mut late, vera.public());
    let request = ProofRequest {
        known_size: for_boris.view().size,
        peer_size: late.view().size,
    };
    let proof = two.prove_state(request).unwrap();
    for_boris.compare(&late.view(), &proof).unwrap();

    // Свои устройства: остается более позднее состояние, раннее сверяется
    let mut first = KeyLogWatcher::default();
    assert_eq!(first.absorb(late.memory().clone()), Ok(None));
    two.publish(&[person("gleb").public().clone()], NOW)
        .unwrap();
    let vera = late.view();
    let mut ahead = KeyLogWatcher::resume(late.memory().clone());
    let proof = two.prove_state(seen_by(&ahead)).unwrap();
    ahead
        .compare(
            &vera,
            &KeyLogProofProto {
                peer_consistency: proof.consistency.clone(),
                ..proof
            },
        )
        .unwrap();
    assert_eq!(first.absorb(ahead.memory().clone()), Ok(Some(vera.clone())));
    assert_eq!(first.view(), ahead.view());
    let request = ProofRequest {
        known_size: first.view().size,
        peer_size: vera.size,
    };
    let proof = two.prove_state(request).unwrap();
    first.compare(&vera, &proof).unwrap();
}

#[test]
fn a_restored_copy_is_accepted_only_as_a_new_generation() {
    let dir = tempfile::tempdir().unwrap();
    let (old, copy) = (dir.path().join("live.redb"), dir.path().join("copy.redb"));
    let mut device = KeyLogWatcher::default();
    let anna = person("anna");
    {
        let log = open_on(open_storage(&old));
        log.publish(&[anna.public().clone()], NOW).unwrap();
    }
    std::fs::copy(&old, &copy).unwrap();
    {
        let log = open_on(open_storage(&old));
        log.publish(&[person("boris").public().clone()], NOW)
            .unwrap();
        check_peer(&log, &mut device, anna.public());
    }
    let storage = open_storage(&copy);
    let restored = open_on(Arc::clone(&storage));
    let proof = restored
        .prove_current(anna.public(), seen_by(&device))
        .unwrap()
        .unwrap();
    assert_eq!(
        device.check(&Subject::Peer(anna.public()), &proof),
        Err(KeyLogError::Rewritten)
    );
    start_new_generation(&storage, tenant(), NOW + 10).unwrap();
    check_peer(&open_on(storage), &mut device, anna.public());
}

#[test]
fn auditors_follow_every_step_and_reject_forged_ones() {
    let dir = tempfile::tempdir().unwrap();
    let log = open_on(open_storage(&dir.path().join("log.redb")));
    let mut device = KeyLogWatcher::default();
    for name in ["anna", "boris", "vera", "gleb"] {
        log.publish(&[person(name).public().clone()], NOW).unwrap();
    }
    let vera = person("dasha");
    log.publish(&[vera.public().clone()], NOW).unwrap();
    let head = check_peer(&log, &mut device, vera.public()).head.unwrap();

    let mut auditor = AuditedLog::default();
    while auditor.size() < head.size {
        let first = auditor.size().saturating_sub(1);
        auditor.extend(&log.audit(first, 2).unwrap()).unwrap();
        let saved = auditor.entries().cloned().collect();
        auditor = AuditedLog::resume(saved);
    }
    auditor.matches(&head).unwrap();

    let good = log.audit(2, 1).unwrap();
    verify_audit(&device.view(), &good).unwrap();
    let mut hidden = good.clone();
    hidden.entries[1].directory_root[0] ^= 1;
    assert!(verify_audit(&device.view(), &hidden).is_err());
    let mut moved = good;
    moved.first_epoch = 1;
    assert!(verify_audit(&device.view(), &moved).is_err());
    assert!(verify_audit(&device.view(), &log.audit(head.size, 1).unwrap()).is_err());
}

//! Что устройство помнит о журнале и чему после этого уже не поверит.

#![allow(clippy::unwrap_used)]

use cryptox_e2ee::AccountKeys;
use cryptox_keylog::{KeyLogError, KeyLogWatcher, Subject};
use cryptox_proto::{KeyLogHeadProto, KeyLogViewProto, PublicKeyBundle, TenantId};
use cryptox_storage::EncryptedStorageEngine;
use ed25519_dalek::{Signer, SigningKey};
use key_log_svc::{KeyLog, KeyLogKeys, ProofRequest, record_restore};
use std::{path::Path, sync::Arc};

const NOW: u64 = 1_790_000_000_000;
const HOUR: u64 = 3_600_000;
/// Записаны числами нарочно: тест заметит, если сроки в коде случайно изменят.
const CLOCK_SLACK_MS: u64 = 12 * HOUR;
const MAX_LOSS_MS: u64 = 30 * 24 * HOUR;
const SIGNING: [u8; 32] = [1; 32];
const VRF: [u8; 32] = [2; 32];

fn tenant() -> TenantId {
    TenantId::from_parts(NOW, [7; 10])
}

fn storage(path: &Path) -> Arc<EncryptedStorageEngine> {
    Arc::new(EncryptedStorageEngine::open_or_create(path, &[9; 32], 64).unwrap())
}

fn open_signed_by(path: &Path, signing: [u8; 32], vrf: [u8; 32]) -> KeyLog {
    let keys = KeyLogKeys {
        signing: signing.into(),
        vrf: vrf.into(),
    };
    KeyLog::open(storage(path), tenant(), keys, NOW).unwrap()
}

fn open(path: &Path) -> KeyLog {
    open_signed_by(path, SIGNING, VRF)
}

/// Восстанавливает базу из копии в `now` и открывает её.
fn restore(copy: &Path, to: &Path, now: u64) -> KeyLog {
    std::fs::copy(copy, to).unwrap();
    record_restore(&storage(to), tenant(), None, now).unwrap();
    open(to)
}

fn person(name: &str) -> AccountKeys {
    AccountKeys::generate(tenant(), name, NOW).unwrap()
}

fn add(log: &KeyLog, name: &str) {
    log.publish(&[person(name).public().clone()], NOW).unwrap();
}

fn see(
    log: &KeyLog,
    device: &mut KeyLogWatcher,
    keys: &PublicKeyBundle,
    now: u64,
) -> Result<(), KeyLogError> {
    let request = ProofRequest {
        known: device.known(),
        peer_size: 0,
    };
    let proof = log.prove_current(keys, &request).unwrap().unwrap();
    device.check(&Subject::Peer(keys), &proof, now)
}

fn sign(head: &mut KeyLogHeadProto) {
    let key = SigningKey::from_bytes(&SIGNING);
    head.signature = key.sign(&head.canonical_signing_bytes()).to_vec();
}

#[test]
fn a_known_log_cannot_change_either_of_its_keys() {
    let dir = tempfile::tempdir().unwrap();
    let anna = person("anna");
    let mut device = KeyLogWatcher::default();
    let log = open(&dir.path().join("log"));
    log.publish(&[anna.public().clone()], NOW).unwrap();
    see(&log, &mut device, anna.public(), NOW).unwrap();

    for (name, signing, vrf) in [("signer", [3; 32], VRF), ("vrf", SIGNING, [3; 32])] {
        let other = open_signed_by(&dir.path().join(name), signing, vrf);
        other.publish(&[anna.public().clone()], NOW).unwrap();
        let mut stranger = KeyLogWatcher::default();
        see(&other, &mut stranger, anna.public(), NOW).unwrap();

        let refused = Err(KeyLogError::WrongSigner);
        assert_eq!(see(&other, &mut device, anna.public(), NOW), refused);
        let audit = other.audit(0, 1).unwrap();
        assert_eq!(
            device.check_audit(0, &audit),
            Err(KeyLogError::WrongSigner),
            "{name}"
        );
        assert_eq!(
            device.absorb(stranger.memory().clone()),
            Err(KeyLogError::WrongSigner),
            "{name}"
        );
    }
}

#[test]
fn a_restore_is_judged_by_when_the_log_was_last_seen_whole() {
    let dir = tempfile::tempdir().unwrap();
    let path = |name: &str| dir.path().join(name);
    let anna = person("anna");
    open(&path("copy"))
        .publish(&[anna.public().clone()], NOW)
        .unwrap();
    std::fs::copy(path("copy"), path("live")).unwrap();
    let live = open(&path("live"));
    add(&live, "boris");
    let mut device = KeyLogWatcher::default();
    see(&live, &mut device, anna.public(), NOW).unwrap();

    let refused = Err(KeyLogError::Rewritten);
    for (name, restored_at, expected) in [
        // Журнал видели целым позже восстановления: на ошибку часов есть запас, но не больше
        ("slack", NOW - CLOCK_SLACK_MS, Ok(())),
        ("too-early", NOW - CLOCK_SLACK_MS - 1, refused),
        // Запись про Бориса устройство знает дольше, чем может теряться
        ("recent-loss", NOW + MAX_LOSS_MS, Ok(())),
        ("old-loss", NOW + MAX_LOSS_MS + 1, refused),
    ] {
        let log = restore(&path("copy"), &path(name), restored_at);
        let mut device = KeyLogWatcher::resume(device.memory().clone());
        let now = restored_at.max(NOW);
        assert_eq!(
            see(&log, &mut device, anna.public(), now),
            expected,
            "{name}"
        );
    }
}

#[test]
fn memory_keeps_every_state_once_and_forgets_the_lost_ones() {
    let dir = tempfile::tempdir().unwrap();
    let path = |name: &str| dir.path().join(name);
    let anna = person("anna");
    let mut device = KeyLogWatcher::default();
    open(&path("copy"))
        .publish(&[anna.public().clone()], NOW)
        .unwrap();
    std::fs::copy(path("copy"), path("live")).unwrap();
    let live = open(&path("live"));
    for _ in 0..2 {
        see(&live, &mut device, anna.public(), NOW).unwrap();
    }
    let kept = live.size();
    assert_eq!(device.known().sizes, [kept]);
    add(&live, "boris");
    for _ in 0..2 {
        see(&live, &mut device, anna.public(), NOW).unwrap();
    }
    assert_eq!(device.known().sizes, [live.size(), kept]);

    let restored = restore(&path("copy"), &path("restored"), NOW + 1);
    for name in ["vera", "gleb"] {
        add(&restored, name);
    }
    see(&restored, &mut device, anna.public(), NOW + 1).unwrap();
    assert_eq!(device.known().sizes, [restored.size(), kept]);
}

#[test]
fn an_owner_notices_a_missing_and_a_replaced_old_key() {
    let dir = tempfile::tempdir().unwrap();
    let log = open(&dir.path().join("log"));
    let first = person("anna");
    log.publish(&[first.public().clone()], NOW).unwrap();
    let second = first.rotate().unwrap();
    log.publish(&[second.public().clone()], NOW).unwrap();
    let proof = log
        .prove_history(second.public(), &ProofRequest::default())
        .unwrap()
        .unwrap();
    let check = |versions: &[PublicKeyBundle]| {
        KeyLogWatcher::default().check(&Subject::Owner(versions), &proof, NOW)
    };
    let (old, new) = (first.public().clone(), second.public().clone());
    let fake = person("anna").public().clone();
    assert_eq!(check(&[old, new.clone()]), Ok(()));
    // В журнале есть ключ, о котором владелец не знает, или вместо его ключа стоит чужой
    for wrong in [vec![new.clone()], vec![fake, new], vec![]] {
        assert_eq!(check(&wrong), Err(KeyLogError::KeysMismatch));
    }
}

#[test]
fn a_signed_head_must_still_match_the_log_behind_it() {
    let dir = tempfile::tempdir().unwrap();
    let path = |name: &str| dir.path().join(name);
    let anna = person("anna");
    let log = open(&path("log"));
    log.publish(&[anna.public().clone()], NOW).unwrap();
    let proof = log.prove_state(&ProofRequest::default()).unwrap();
    let mut device = KeyLogWatcher::default();
    see(&log, &mut device, anna.public(), NOW).unwrap();

    // Подпись верная, но последнее состояние каталога в дереве не лежит
    let mut forged = proof.clone();
    let head = forged.head.as_mut().unwrap();
    head.latest.as_mut().unwrap().directory_root[0] ^= 1;
    sign(head);
    let mine = device.view();
    assert_eq!(
        KeyLogWatcher::default().compare(&mine, &forged, NOW),
        Err(KeyLogError::Rewritten)
    );

    // Собеседник видел больше записей, чем показывает сервер, или прислал пустое состояние
    for size in [0, mine.size + 1] {
        let theirs = KeyLogViewProto {
            size,
            ..mine.clone()
        };
        assert_eq!(
            KeyLogWatcher::default().compare(&theirs, &proof, NOW),
            Err(KeyLogError::Rewritten),
            "{size}"
        );
    }
    assert!(!device.needs_comparison(&KeyLogViewProto::default()));

    // Шаг из журнала после честного восстановления годится, а из «прежнего» поколения нет
    drop(log);
    let restored = restore(&path("log"), &path("restored"), NOW);
    let mut audit = restored.audit(0, 1).unwrap();
    assert!(device.check_audit(0, &audit).is_ok());
    see(&restored, &mut device, anna.public(), NOW).unwrap();
    let head = audit.head.as_mut().unwrap();
    head.generation = 1;
    sign(head);
    assert_eq!(device.check_audit(0, &audit), Err(KeyLogError::Rewritten));
}

/// Двум устройствам одного человека показали журналы одной длины, но с разными записями.
#[test]
fn devices_that_saw_different_logs_of_one_size_expose_the_server() {
    let dir = tempfile::tempdir().unwrap();
    let anna = person("anna");
    let logs = ["one", "two"].map(|name| open(&dir.path().join(name)));
    let mut devices = [&logs[0], &logs[1]].map(|log| {
        log.publish(&[anna.public().clone()], NOW).unwrap();
        add(log, "boris");
        let mut device = KeyLogWatcher::default();
        see(log, &mut device, anna.public(), NOW).unwrap();
        device
    });
    let before = devices[0].view();
    assert_eq!(before.size, devices[1].view().size);
    let same = devices[0].memory().clone();
    assert_eq!(devices[0].absorb(same), Ok(None));
    let other = devices[1].memory().clone();
    assert_eq!(devices[0].absorb(other), Err(KeyLogError::Rewritten));
    assert_eq!(devices[0].view(), before, "отвергнутое не запоминается");

    // Один журнал ушел вперед, но старое расхождение осталось в памяти
    add(&logs[1], "vera");
    see(&logs[1], &mut devices[1], anna.public(), NOW).unwrap();
    let other = devices[1].memory().clone();
    assert_eq!(devices[0].absorb(other), Err(KeyLogError::Rewritten));
}

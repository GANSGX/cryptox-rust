//! Подделанные ответы: каждый по отдельности похож на правду, потому что собран из настоящих.

#![allow(clippy::unwrap_used)]

use cryptox_e2ee::AccountKeys;
use cryptox_keylog::{AuditedLog, KeyLogError, KeyLogWatcher, Subject, verify_audit};
use cryptox_proto::{KeyLogHeadProto, PublicKeyBundle, TenantId};
use cryptox_storage::EncryptedStorageEngine;
use ed25519_dalek::{Signer, SigningKey};
use key_log_svc::{KeyLog, KeyLogKeys, ProofRequest};
use std::sync::Arc;
use tempfile::TempDir;

const NOW: u64 = 1_790_000_000_000;

fn person(name: &str) -> PublicKeyBundle {
    let tenant = TenantId::from_parts(NOW, [7; 10]);
    let keys = AccountKeys::generate(tenant, name, NOW).unwrap();
    keys.public().clone()
}

/// Журнал с людьми, у каждого экземпляра свои. Ключ подписи у всех журналов один и тот же.
fn log_of(people: &[PublicKeyBundle]) -> (KeyLog, TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("log.redb");
    let storage = Arc::new(EncryptedStorageEngine::open_or_create(path, &[9; 32], 64).unwrap());
    let keys = KeyLogKeys {
        signing: [1; 32].into(),
        vrf: [2; 32].into(),
    };
    let log = KeyLog::open(storage, TenantId::from_parts(NOW, [7; 10]), keys, NOW).unwrap();
    for keys in people {
        log.publish(std::slice::from_ref(keys), NOW).unwrap();
    }
    (log, dir)
}

fn some_log() -> (KeyLog, TempDir) {
    log_of(&["anna", "boris", "vera", "gleb"].map(person))
}

fn head_of(log: &KeyLog) -> KeyLogHeadProto {
    let proof = log.prove_state(&ProofRequest::default()).unwrap();
    proof.head.unwrap()
}

#[test]
fn a_head_without_the_right_signature_is_refused() {
    let anna = person("anna");
    let (log, _dir) = log_of(std::slice::from_ref(&anna));
    let good = log
        .prove_current(&anna, &ProofRequest::default())
        .unwrap()
        .unwrap();
    let check = |change: fn(&mut KeyLogHeadProto)| {
        let mut proof = good.clone();
        change(proof.head.as_mut().unwrap());
        KeyLogWatcher::default().check(&Subject::Peer(&anna), &proof, NOW)
    };
    assert_eq!(check(|_| ()), Ok(()));
    let forged: [fn(&mut KeyLogHeadProto); 3] = [
        |head| head.signature[0] ^= 1,
        // Подпись чужим ключом
        |head| {
            let thief = SigningKey::from_bytes(&[3; 32]);
            head.signature = thief.sign(&head.canonical_signing_bytes()).to_vec();
        },
        // Подписано другое время
        |head| head.latest.as_mut().unwrap().published_at_ms += 1,
    ];
    for change in forged {
        assert_eq!(check(change), Err(KeyLogError::WrongSigner));
    }

    let mut audit = log.audit(0, 1).unwrap();
    assert_eq!(verify_audit(&audit), Ok(()));
    audit.head.as_mut().unwrap().signature[0] ^= 1;
    assert_eq!(verify_audit(&audit), Err(KeyLogError::WrongSigner));
    let mut head = head_of(&log);
    let mut auditor = AuditedLog::default();
    auditor.extend(&log.audit(0, 1).unwrap()).unwrap();
    assert_eq!(auditor.matches(&head), Ok(()));
    head.signature[0] ^= 1;
    assert_eq!(auditor.matches(&head), Err(KeyLogError::WrongSigner));
}

#[test]
fn an_auditor_refuses_steps_that_do_not_follow_from_each_other() {
    let (log, _dir) = some_log();
    let good = log.audit(0, 3).unwrap();
    assert_eq!(AuditedLog::default().extend(&good), Ok(()));

    // Каталог в одном из состояний переписан
    for entry in 0..good.entries.len() {
        let mut rewritten = good.clone();
        rewritten.entries[entry].directory_root[0] ^= 1;
        assert_eq!(
            AuditedLog::default().extend(&rewritten),
            Err(KeyLogError::Rewritten)
        );
    }
    // Состояний больше, чем доказательств: последнее никто не доказал
    let mut unproven = good.clone();
    unproven.append_only = log.audit(0, 2).unwrap().append_only;
    // Доказательство от другого шага
    let mut shifted = good.clone();
    shifted.append_only = log.audit(1, 3).unwrap().append_only;
    // Одно состояние без единого перехода
    let mut lonely = good;
    lonely.entries.truncate(1);
    lonely.append_only.clear();
    for bad in [unproven, shifted, lonely] {
        assert_eq!(
            AuditedLog::default().extend(&bad),
            Err(KeyLogError::Malformed)
        );
    }
}

#[test]
fn an_auditor_continues_only_the_log_it_knows() {
    let (log, _dir) = some_log();
    let (other, _other_dir) = some_log();
    let mut auditor = AuditedLog::default();
    auditor.extend(&log.audit(0, 2).unwrap()).unwrap();

    // Чужое продолжение с того же места и своё, но не с того
    for wrong in [other.audit(2, 1), log.audit(1, 1), log.audit(3, 1)] {
        assert_eq!(auditor.extend(&wrong.unwrap()), Err(KeyLogError::Rewritten));
    }
    assert_eq!(auditor.size(), 3, "отвергнутое не запоминается");
    assert_eq!(auditor.matches(&head_of(&log)), Err(KeyLogError::Rewritten));
    auditor.extend(&log.audit(2, 2).unwrap()).unwrap();
    assert_eq!(auditor.matches(&head_of(&log)), Ok(()));
    // Размер тот же и подпись верная, но журнал другой
    assert_eq!(head_of(&other).size, auditor.size());
    assert_eq!(
        auditor.matches(&head_of(&other)),
        Err(KeyLogError::Rewritten)
    );

    let shorter = auditor.keep(2);
    assert_eq!(shorter.size(), 2);
}

use super::{NOW, NOW_MS, person, tenant};
use crate::{
    Account,
    key_log::{KeyLog, LogVerdict, log_view_size},
};
use cryptox_proto::{KeyLogKnownProto, PublicKeyBundle};
use cryptox_storage::EncryptedStorageEngine;
use key_log_svc::{KeyLog as ServerLog, KeyLogKeys, ProofRequest};
use prost::Message;
use std::{path::Path, sync::Arc};

fn keys_of(account: &Account) -> PublicKeyBundle {
    PublicKeyBundle::decode(&*account.public_keys()).unwrap()
}

fn server_log(path: &Path, people: &[&Account]) -> ServerLog {
    let storage = EncryptedStorageEngine::open_or_create(path, &[9; 32], 64).unwrap();
    let keys = KeyLogKeys {
        signing: [1; 32].into(),
        vrf: [2; 32].into(),
    };
    let log = ServerLog::open(Arc::new(storage), tenant(), keys, NOW_MS).unwrap();
    for person in people {
        log.publish(&[keys_of(person)], NOW_MS).unwrap();
    }
    log
}

fn seen_by(device: &KeyLog, peer_size: u64) -> ProofRequest {
    ProofRequest {
        known: KeyLogKnownProto::decode(&*device.known()).unwrap(),
        peer_size,
    }
}

fn check_peer(log: &ServerLog, device: &mut KeyLog, real: &Account, shown: &Account) -> LogVerdict {
    let proof = log
        .prove_current(&keys_of(real), &seen_by(device, 0))
        .unwrap()
        .unwrap();
    device.check_peer(&shown.key_chain(), &proof.encode_to_vec(), NOW)
}

#[test]
fn an_honest_log_passes_every_check() {
    let dir = tempfile::tempdir().unwrap();
    let (anna, boris) = (person("anna"), person("boris"));
    let log = server_log(&dir.path().join("log.redb"), &[&anna, &boris]);
    let mut device = KeyLog::new();
    assert!(device.size() < 1.0 && device.generation() < 1.0);
    assert!(check_peer(&log, &mut device, &boris, &boris) == LogVerdict::Honest);
    assert!(device.size() > 1.0 && device.generation() > 0.0);
    assert!((log_view_size(&device.view()).unwrap() - device.size()).abs() < f64::EPSILON);

    let proof = log
        .prove_history(&keys_of(&anna), &seen_by(&device, 0))
        .unwrap()
        .unwrap()
        .encode_to_vec();
    assert!(device.check_owner(&anna, &proof, NOW) == LogVerdict::Honest);

    let step = log.audit(1, 1).unwrap().encode_to_vec();
    assert_eq!(device.audit(1.0, &step).unwrap(), device.view());
    assert!(device.audit(2.0, &step).is_err(), "показан другой шаг");
    assert!(device.audit(1.0, b"junk").is_err());

    // Второе устройство того же человека видело тот же журнал
    let mut phone = KeyLog::new();
    phone.absorb(&device.memory()).unwrap();
    assert_eq!(phone.view(), device.view());
    assert!(!phone.needs_comparison(&device.view()));
    assert!(phone.absorb(b"junk").is_err());
}

#[test]
fn replaced_keys_and_junk_are_noticed() {
    let dir = tempfile::tempdir().unwrap();
    let (anna, fake) = (person("anna"), person("anna"));
    let log = server_log(&dir.path().join("log.redb"), &[&anna]);
    let mut device = KeyLog::new();
    assert!(check_peer(&log, &mut device, &anna, &fake) == LogVerdict::WrongKeys);
    assert!(device.check_peer(b"junk", &[], NOW) == LogVerdict::WrongKeys);
    assert!(device.check_peer(&anna.key_chain(), b"junk", NOW) == LogVerdict::BrokenLog);
    assert!(device.check_owner(&anna, b"junk", NOW) == LogVerdict::BrokenLog);
    assert!(device.compare(b"junk", b"junk", NOW) == LogVerdict::BrokenLog);
    assert!(!device.needs_comparison(b"junk"));
    assert!(log_view_size(b"junk").is_err());
}

#[test]
fn two_versions_of_the_log_are_exposed() {
    let dir = tempfile::tempdir().unwrap();
    let (anna, boris, vera) = (person("anna"), person("boris"), person("vera"));
    let one = server_log(&dir.path().join("one.redb"), &[&anna, &boris]);
    let two = server_log(&dir.path().join("two.redb"), &[&anna, &vera]);
    let (mut ours, mut theirs) = (KeyLog::new(), KeyLog::new());
    assert!(check_peer(&one, &mut ours, &anna, &anna) == LogVerdict::Honest);
    assert!(check_peer(&two, &mut theirs, &anna, &anna) == LogVerdict::Honest);

    let view = theirs.view();
    assert!(ours.needs_comparison(&view));
    let proof = one.prove_state(&seen_by(&ours, one.size())).unwrap();
    let verdict = ours.compare(&view, &proof.encode_to_vec(), NOW);
    assert!(verdict == LogVerdict::BrokenLog);
}

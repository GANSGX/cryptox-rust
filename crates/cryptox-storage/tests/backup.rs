//! Копия снимается на ходу, подмена обнаруживается, восстановление ничего не затирает.

#![allow(clippy::unwrap_used)]

use cryptox_proto::{
    ChannelId, EncryptedEnvelope, MessageId, NONCE_LEN, PROTOCOL_VERSION_V1, TenantId, UserId,
};
use cryptox_storage::{
    EncryptedStorageEngine, LoginNotice, NewChunk, PersistedSession, StorageError, add_root_key,
    restore_backup, retire_other_root_keys,
};
use std::{
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
};
use tempfile::tempdir;

const NOW: u64 = 1_790_000_000_000;
const ROOT: [u8; 32] = [0x42; 32];
static RUNNING: AtomicBool = AtomicBool::new(false);

fn open(path: &Path) -> EncryptedStorageEngine {
    EncryptedStorageEngine::open_or_create(path, &ROOT, 64).unwrap()
}

fn restore(from: &Path, key: &[u8; 32], to: &Path) -> Result<u64, StorageError> {
    restore_backup(from, key, to, |_| Ok(())).map(|info| info.records)
}

fn message(tenant: TenantId, channel: ChannelId, n: u64) -> EncryptedEnvelope {
    EncryptedEnvelope {
        protocol_version: PROTOCOL_VERSION_V1,
        sender_user_id: tenant.to_vec(),
        key_epoch: 1,
        nonce: vec![0; NONCE_LEN],
        ed25519_signature: vec![0; 64],
        tenant_id: tenant.to_vec(),
        channel_id: channel.to_vec(),
        message_id: MessageId::from_parts(NOW + n, [n as u8; 10]).to_vec(),
        ciphertext: vec![n as u8; 64],
        ..EncryptedEnvelope::default()
    }
}

#[test]
fn a_copy_of_a_busy_database_is_complete_and_belongs_to_one_moment() {
    let dir = tempdir().unwrap();
    let engine = open(&dir.path().join("live.redb"));
    let (tenant, channel, user) = (TenantId::new_v7(), ChannelId::new_v7(), UserId::new_v7());
    let send = |n| engine.commit_messages_batch(&[message(tenant, channel, n)]);
    for n in 0..50 {
        send(n).unwrap();
    }
    let chunk = NewChunk {
        media_id: [1; 16],
        index: 0,
        data: &[9; 5_000],
        owner: user,
        now_ms: NOW,
        max_media_bytes: 10_000,
    };
    engine.put_media_chunk(tenant, &chunk).unwrap();
    let session = PersistedSession {
        username: "anna".to_string(),
        created_ms: NOW,
        last_used_ms: NOW,
        device_name: "Chrome 143, Windows 11".to_string(),
        device_model: String::new(),
        last_address: "203.0.113.24".to_string(),
        is_announced: true,
    };
    engine.put_sessions(tenant, &[([3; 32], session)]).unwrap();
    let login = LoginNotice {
        device_id: vec![4; 16],
        created_ms: NOW,
        ..LoginNotice::default()
    };
    engine
        .add_login_notice(tenant, user, login.clone())
        .unwrap();

    // Сообщения продолжают приходить, пока снимается копия
    let copy = dir.path().join("copy.redb");
    let stop = AtomicBool::new(false);
    let info = std::thread::scope(|scope| {
        let writer = scope.spawn(|| {
            let mut n = 50;
            while !stop.load(Ordering::Relaxed) {
                send(n).unwrap();
                n += 1;
            }
            n
        });
        let info = engine.backup_to(&copy, NOW, &RUNNING).unwrap();
        stop.store(true, Ordering::Relaxed);
        assert!(writer.join().unwrap() > 50, "запись стояла");
        info
    });
    assert_eq!(info.created_ms, NOW);
    assert!(matches!(
        engine.backup_to(&copy, NOW, &RUNNING),
        Err(StorageError::File(_))
    ));
    let stopped = engine.backup_to(&dir.path().join("no.redb"), NOW, &AtomicBool::new(true));
    assert!(matches!(stopped, Err(StorageError::Cancelled)));

    let target = dir.path().join("restored.redb");
    assert_eq!(restore(&copy, &ROOT, &target).unwrap(), info.records);
    let names: Vec<_> = std::fs::read_dir(dir.path())
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    assert_eq!(names.len(), 3, "черновики остались: {names:?}");

    let restored = open(&target);
    let page = restored
        .fetch_channel_history_from_disk(tenant, channel, None, 200)
        .unwrap();
    assert!(page.envelopes.len() >= 50);
    // Чат без пропусков: копия взята на один момент
    for (n, envelope) in page.envelopes.iter().rev().enumerate() {
        let newest = page.envelopes.len() - 1;
        if !page.has_more {
            assert_eq!(*envelope, message(tenant, channel, (newest - n) as u64));
        }
    }
    let file = restored.fetch_media_chunks(tenant, [1; 16], 0, 1).unwrap();
    assert_eq!(file.0, [vec![9; 5_000]]);
    assert!(restored.load_all_sessions(tenant).unwrap().is_empty());
    assert_eq!(restored.login_notices(tenant, user).unwrap(), [login]);
    assert!(
        restored
            .login_notices(tenant, UserId::new_v7())
            .unwrap()
            .is_empty()
    );
    assert!(matches!(
        restore(&copy, &ROOT, &target),
        Err(StorageError::File(_))
    ));
}

#[test]
fn damaged_foreign_and_ordinary_files_are_not_restored() {
    let dir = tempdir().unwrap();
    let live = dir.path().join("live.redb");
    let copy = dir.path().join("copy.redb");
    let (tenant, channel) = (TenantId::new_v7(), ChannelId::new_v7());
    {
        let engine = open(&live);
        for n in 0..3 {
            engine
                .commit_messages_batch(&[message(tenant, channel, n)])
                .unwrap();
        }
        engine.backup_to(&copy, NOW, &RUNNING).unwrap();
    }
    let target = dir.path().join("target.redb");
    assert!(matches!(
        restore(&live, &ROOT, &target),
        Err(StorageError::NotABackup)
    ));
    assert!(matches!(
        restore(&copy, &[1; 32], &target),
        Err(StorageError::WrongRootKey)
    ));

    // Из копии пропало одно сообщение
    let cut = dir.path().join("cut.redb");
    std::fs::copy(&copy, &cut).unwrap();
    let id = MessageId::from_parts(NOW + 1, [1; 10]);
    assert!(
        open(&cut)
            .delete_message(tenant, channel, id)
            .unwrap()
            .is_some()
    );
    assert!(matches!(
        restore(&cut, &ROOT, &target),
        Err(StorageError::DiskTamperDetected)
    ));
    assert!(!target.exists());

    // Корневой ключ копии меняется так же, как у базы
    let next = [0x77; 32];
    add_root_key(&copy, &ROOT, &next).unwrap();
    retire_other_root_keys(&copy, &next).unwrap();
    assert!(restore(&copy, &ROOT, &target).is_err());
    // Три сообщения и место, которое они занимают
    assert_eq!(restore(&copy, &next, &target).unwrap(), 4);
    let restored = EncryptedStorageEngine::open_or_create(&target, &next, 64).unwrap();
    let sender = UserId::from_slice(&message(tenant, channel, 0).sender_user_id).unwrap();
    let used = restored.message_bytes(tenant, sender).unwrap();
    assert!(used > 0);
    restored.delete_message(tenant, channel, id).unwrap();
    assert!(restored.message_bytes(tenant, sender).unwrap() < used);
}

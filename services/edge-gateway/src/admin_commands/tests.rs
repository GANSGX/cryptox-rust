//! Служебные команды: восстановление и замена ключа базы.

#![allow(clippy::unwrap_used)]

use super::*;
use crate::{
    backups::{BackupOptions, Backups},
    disk_space::DiskSpace,
};
use cryptox_storage::EncryptedStorageEngine;
use key_log_svc::{KeyLog, KeyLogKeys};
use std::sync::Arc;

fn paths(root: &Path) -> DataPaths {
    let path = |name: &str| Some(root.join(name).to_str().unwrap().to_string());
    DataPaths::load(|name| match name {
        "CRYPTOX_DB_PATH" => path("a.redb"),
        "CRYPTOX_SECRETS_DIR" => path("keys"),
        "CRYPTOX_BACKUP_DIR" => path("copies"),
        _ => None,
    })
}

fn call(paths: &DataPaths, args: &[&str]) -> Result<String, String> {
    let args: Vec<_> = args.iter().map(ToString::to_string).collect();
    run(&args, paths)
}

/// Снимает копию базы, которую открывает `key`.
fn make_copy(paths: &DataPaths, key: &ServiceKey) -> PathBuf {
    let engine = EncryptedStorageEngine::open_or_create(&paths.db, key, 64).unwrap();
    let options = BackupOptions {
        dir: paths.backups.clone().unwrap(),
        every_ms: 1,
        keep: 9,
    };
    let engine = Arc::new(engine);
    // Как у работающего сервера: журнал ключей появляется при первом запуске
    let keys = KeyLogKeys {
        signing: [1; 32].into(),
        vrf: [2; 32].into(),
    };
    KeyLog::open(Arc::clone(&engine), tenant_id().unwrap(), keys, 1).unwrap();
    let disk = DiskSpace::new(paths.db.clone(), 0);
    let copy = Backups::open(options).unwrap().run(&engine, &disk).unwrap();
    // Имя состоит из времени до секунды, а тесту нужны две копии сразу
    let free = (0..60)
        .map(|n| copy.with_file_name(format!("cryptox-20250101-0000{n:02}.redb")))
        .find(|path| !path.exists())
        .unwrap();
    fs::rename(&copy, &free).unwrap();
    free
}

#[test]
fn a_second_restore_warns_how_long_people_cannot_write() {
    let root = tempfile::tempdir().unwrap();
    let paths = paths(root.path());
    let keys = ServerSecrets::load_or_create(&paths.secrets, &paths.db).unwrap();
    let first = make_copy(&paths, &keys.storage_key);
    let restore = |copy: &Path| {
        fs::remove_file(&paths.db).unwrap();
        call(&paths, &["restore", copy.to_str().unwrap()]).unwrap()
    };
    assert!(!restore(&first).contains("недавно уже восстанавливали"));
    // Копия та же самая и о первом восстановлении не знает
    let report = restore(&first);
    assert!(report.contains("недавно уже восстанавливали"), "{report}");
    let second = make_copy(&paths, &keys.storage_key);
    assert!(restore(&second).contains("недавно уже восстанавливали"));

    fs::remove_file(&paths.db).unwrap();
    let junk = root.path().join("junk.redb");
    fs::write(&junk, b"not a database").unwrap();
    assert!(call(&paths, &["restore", junk.to_str().unwrap()]).is_err());
    assert!(!paths.db.exists(), "испорченная копия не стала базой");
    fs::write(paths.secrets.join(RESTORES_FILE), b"junk").unwrap();
    let refused = call(&paths, &["restore", second.to_str().unwrap()]).unwrap_err();
    assert!(refused.contains(RESTORES_FILE), "{refused}");
}

#[test]
fn a_copy_with_its_own_key_is_reported_and_left_alone() {
    let root = tempfile::tempdir().unwrap();
    let paths = paths(root.path());
    ServerSecrets::load_or_create(&paths.secrets, &paths.db).unwrap();
    let key = |paths: &DataPaths| ServerSecrets::load(&paths.secrets).unwrap().storage_key;
    make_copy(&paths, &key(&paths));
    let alien_key: ServiceKey = [7; 32].into();
    let elsewhere = DataPaths::load(|name| match name {
        "CRYPTOX_DB_PATH" => Some(root.path().join("b.redb").to_str().unwrap().into()),
        "CRYPTOX_BACKUP_DIR" => Some(root.path().join("copies").to_str().unwrap().into()),
        _ => None,
    });
    let alien = make_copy(&elsewhere, &alien_key);
    for old in 1..=2 {
        let before = key(&paths);
        let report = call(&paths, &["rotate-root-key"]).unwrap();
        assert!(report.contains("у копий: 1"), "{report}");
        assert!(report.contains(alien.to_str().unwrap()), "{report}");
        let kept = read_key(&paths.secrets.join(format!("storage.key.old-{old}"))).unwrap();
        assert_eq!(kept, before, "прежний ключ не потерян");
    }
    assert!(EncryptedStorageEngine::open_or_create(&alien, &alien_key, 64).is_ok());
}

#[test]
fn root_key_changes_with_its_copies_and_survives_an_interruption() {
    let root = tempfile::tempdir().unwrap();
    let paths = paths(root.path());
    let first = ServerSecrets::load_or_create(&paths.secrets, &paths.db).unwrap();
    let copy = {
        let engine =
            EncryptedStorageEngine::open_or_create(&paths.db, &first.storage_key, 64).unwrap();
        let busy = call(&paths, &["rotate-root-key"]).unwrap_err();
        assert!(busy.contains("остановлен"), "{busy}");
        let options = BackupOptions {
            dir: paths.backups.clone().unwrap(),
            every_ms: 1,
            keep: 3,
        };
        let disk = DiskSpace::new(paths.db.clone(), 0);
        Backups::open(options).unwrap().run(&engine, &disk).unwrap()
    };
    let copy = copy.to_str().unwrap();
    // Черновик нового ключа остался от прерванной попытки и используется дальше
    let draft = read_key(&paths.secrets.join("storage.key.next")).unwrap();
    call(&paths, &["rotate-root-key"]).unwrap();
    let second = ServerSecrets::load(&paths.secrets).unwrap();
    assert_eq!(second.storage_key, draft);
    assert_eq!(second.service_key, first.service_key);
    let old = read_key(&paths.secrets.join("storage.key.old-1")).unwrap();
    assert_eq!(old, first.storage_key);
    assert!(EncryptedStorageEngine::open_or_create(&paths.db, &old, 64).is_err());

    call(&paths, &["check-backup", copy]).unwrap();
    assert!(call(&paths, &["restore", copy]).is_err(), "база на месте");
    fs::rename(&paths.db, root.path().join("moved.redb")).unwrap();
    call(&paths, &["restore", copy]).unwrap();
    assert!(EncryptedStorageEngine::open_or_create(&paths.db, &draft, 64).is_ok());
    assert!(
        call(&paths, &["drop-everything"])
            .unwrap_err()
            .contains("restore")
    );
}

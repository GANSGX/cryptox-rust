//! Команды владельца сервера: `cryptox_server <команда>`. Сервер на это время останавливают.

use crate::{
    backups,
    config::DataPaths,
    secrets::{STORAGE_KEY_FILE, ServerSecrets, random_key, read_key, write_new_key},
    state::{GatewayState, tenant_id},
};
use cryptox_keylog::CLOCK_SLACK_MS;
use cryptox_storage::{
    ServiceKey, StorageError, add_root_key, restore_backup, retire_other_root_keys, verify_backup,
};
use std::{
    fs,
    path::{Path, PathBuf},
};

pub const USAGE: &str = "cryptox_server                      запустить сервер
cryptox_server check-backup <файл>  проверить резервную копию
cryptox_server restore <файл>       восстановить базу из копии
cryptox_server rotate-root-key      заменить ключ базы storage.key";

pub fn run(args: &[String], paths: &DataPaths) -> Result<String, String> {
    match args {
        [command, file] if command == "check-backup" => check(paths, Path::new(file)),
        [command, file] if command == "restore" => restore(paths, Path::new(file)),
        [command] if command == "rotate-root-key" => rotate_root_key(paths),
        _ => Err(format!("Неизвестная команда. Доступны:\n{USAGE}")),
    }
}

fn check(paths: &DataPaths, file: &Path) -> Result<String, String> {
    let keys = ServerSecrets::load(&paths.secrets)?;
    let info = verify_backup(file, &keys.storage_key).map_err(|e| e.to_string())?;
    Ok(format!("Копия цела, записей: {}", info.records))
}

/// Восстанавливает базу на пустое место: старую владелец убирает сам, чтобы не потерять ее
/// по ошибке.
fn restore(paths: &DataPaths, file: &Path) -> Result<String, String> {
    if paths.db.exists() {
        return Err(format!(
            "База {} уже есть. Остановите сервер и переименуйте ее, затем повторите",
            paths.db.display()
        ));
    }
    let keys = ServerSecrets::load(&paths.secrets)?;
    let tenant = tenant_id()?;
    let now_ms = GatewayState::now_ms();
    let mut accepted_from = now_ms;
    let info = restore_backup(file, &keys.storage_key, &paths.db, |engine| {
        accepted_from = key_log_svc::record_restore(engine, tenant, now_ms)
            .map_err(|e| StorageError::File(e.to_string()))?;
        Ok(())
    })
    .map_err(|e| e.to_string())?;
    let mut report = format!(
        "База восстановлена, записей: {}. Людям нужно войти заново. Пароли и переписка те, что \
         были на момент копии",
        info.records
    );
    let early = accepted_from.saturating_sub(now_ms + CLOCK_SLACK_MS);
    if early > 0 {
        report.push_str(&format!(
            "\nЭту базу недавно уже восстанавливали. Приложения, которые видели прежнюю, не дадут \
             писать еще {} ч: так они защищаются от подмены ключей",
            early.div_ceil(3_600_000)
        ));
    }
    Ok(report)
}

fn explain(path: &Path, e: &StorageError) -> String {
    match e {
        StorageError::Redb(reason) => format!(
            "{} не открывается, сервер должен быть остановлен: {reason}",
            path.display()
        ),
        other => format!("{}: {other}", path.display()),
    }
}

/// Меняет корневой ключ. Если работа прервется, повторный запуск ее закончит: до последнего
/// шага базу открывают оба ключа.
fn rotate_root_key(paths: &DataPaths) -> Result<String, String> {
    let file = paths.secrets.join(STORAGE_KEY_FILE);
    let draft = paths.secrets.join(format!("{STORAGE_KEY_FILE}.next"));
    let current = read_key(&file)?;
    let next = if draft.exists() {
        read_key(&draft)?
    } else {
        let fresh = random_key();
        write_new_key(&draft, &fresh)?;
        fresh
    };
    add_root_key(&paths.db, &current, &next).map_err(|e| explain(&paths.db, &e))?;
    let (copies, foreign) = rewrap_copies(paths, &current, &next)?;

    let previous = keep_previous(&paths.secrets, &current)?;
    fs::rename(&draft, &file).map_err(|e| format!("ключ {} не заменен: {e}", file.display()))?;
    for path in std::iter::once(&paths.db).chain(&copies) {
        retire_other_root_keys(path, &next).map_err(|e| explain(path, &e))?;
    }
    let mut report = format!(
        "Ключ базы заменен, вместе с ним у копий: {}. Прежний ключ сохранен в {}: он нужен только \
         для копий, которые лежат в других местах. Уберите его с сервера",
        copies.len(),
        previous.display()
    );
    for path in foreign {
        report.push_str(&format!("\nСвой ключ остался у копии {}", path.display()));
    }
    Ok(report)
}

/// Добавляет новый ключ к копиям. Второй список: копии, снятые с еще более старым ключом.
fn rewrap_copies(
    paths: &DataPaths,
    current: &ServiceKey,
    next: &ServiceKey,
) -> Result<(Vec<PathBuf>, Vec<PathBuf>), String> {
    let Some(dir) = paths.backups.as_deref().filter(|dir| dir.exists()) else {
        return Ok((Vec::new(), Vec::new()));
    };
    let (mut done, mut foreign) = (Vec::new(), Vec::new());
    for path in backups::list(dir).map_err(|e| format!("{}: {e}", dir.display()))? {
        match add_root_key(&path, current, next) {
            Ok(()) => done.push(path),
            Err(StorageError::WrongRootKey) => foreign.push(path),
            Err(e) => return Err(explain(&path, &e)),
        }
    }
    Ok((done, foreign))
}

fn keep_previous(dir: &Path, key: &ServiceKey) -> Result<PathBuf, String> {
    let mut number = 1;
    loop {
        let path = dir.join(format!("{STORAGE_KEY_FILE}.old-{number}"));
        if !path.exists() {
            write_new_key(&path, key)?;
            return Ok(path);
        }
        // Замену прервали после этого шага
        if read_key(&path)? == *key {
            return Ok(path);
        }
        number += 1;
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::{
        backups::{BackupOptions, Backups},
        disk_space::DiskSpace,
    };
    use cryptox_storage::EncryptedStorageEngine;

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
}

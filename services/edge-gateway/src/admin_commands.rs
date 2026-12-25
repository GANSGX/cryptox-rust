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
use key_log_svc::RestoreHistory;
use std::{
    fs,
    io::ErrorKind,
    path::{Path, PathBuf},
};

/// Список восстановлений. Лежит рядом с ключами, потому что база при восстановлении заменяется.
const RESTORES_FILE: &str = "restores.log";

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
    let remembered = read_history(&paths.secrets)?;
    let (mut accepted_from, mut history) = (now_ms, None);
    let info = restore_backup(file, &keys.storage_key, &paths.db, |engine| {
        let done = key_log_svc::record_restore(engine, tenant, remembered.as_ref(), now_ms)
            .map_err(|e| StorageError::File(e.to_string()))?;
        (accepted_from, history) = (done.accepted_from_ms, done.history);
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
    if let Some(Err(e)) = history.map(|history| save_history(&paths.secrets, &history)) {
        report.push_str(&format!(
            "\nСписок восстановлений не сохранен: {e}. Прежние копии больше не подойдут, \
             запустите сервер и дождитесь новой"
        ));
    }
    Ok(report)
}

fn read_history(secrets: &Path) -> Result<Option<RestoreHistory>, String> {
    let file = secrets.join(RESTORES_FILE);
    let raw = match fs::read(&file) {
        Ok(raw) => raw,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(format!("файл {} не читается: {e}", file.display())),
    };
    RestoreHistory::from_bytes(&raw)
        .map(Some)
        .map_err(|_| format!("файл {} поврежден", file.display()))
}

fn save_history(secrets: &Path, history: &RestoreHistory) -> std::io::Result<()> {
    let draft = secrets.join(format!("{RESTORES_FILE}.next"));
    fs::write(&draft, history.to_bytes())?;
    fs::File::options().write(true).open(&draft)?.sync_all()?;
    fs::rename(&draft, secrets.join(RESTORES_FILE))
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
mod tests;

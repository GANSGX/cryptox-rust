//! Настройки сервера из переменных окружения и ключ шифрования базы.

use crate::{
    hex::to_hex,
    state::{StateOptions, StorageOptions},
};
use rand_core::{OsRng, RngCore};
use std::{
    fs::{self, OpenOptions},
    io::{ErrorKind, Write},
    net::SocketAddr,
    path::{Path, PathBuf},
};

const DEFAULT_BIND: &str = "127.0.0.1:8080";
const DEFAULT_DB: &str = "cryptox_enterprise.redb";

pub struct ServerConfig {
    pub bind: SocketAddr,
    pub options: StateOptions,
}

impl ServerConfig {
    /// `lookup` отдает значение переменной, поэтому настройки проверяются тестами без окружения.
    pub fn load(lookup: impl Fn(&str) -> Option<String>) -> Result<Self, String> {
        let get = |name: &str| lookup(name).filter(|v| !v.trim().is_empty());
        let flag = |name: &str| get(name).is_some_and(|v| v.trim() == "1");
        let bind = get("CRYPTOX_BIND").unwrap_or_else(|| DEFAULT_BIND.to_string());
        let bind = bind
            .trim()
            .parse()
            .map_err(|_| format!("CRYPTOX_BIND: ожидается адрес вида {DEFAULT_BIND}"))?;
        let path = PathBuf::from(get("CRYPTOX_DB_PATH").unwrap_or_else(|| DEFAULT_DB.to_string()));
        let root_key = match get("CRYPTOX_STORAGE_KEY") {
            Some(raw) => parse_key(&raw)
                .ok_or("CRYPTOX_STORAGE_KEY: ожидается 64 шестнадцатеричных символа")?,
            None => {
                let file = get("CRYPTOX_STORAGE_KEY_FILE")
                    .map_or_else(|| default_key_path(&path), PathBuf::from);
                load_or_create_key(&file, &path)?
            }
        };
        let defaults = StateOptions::default();
        let auth_attempts_per_minute = match get("CRYPTOX_AUTH_ATTEMPTS_PER_MINUTE") {
            Some(raw) => raw
                .trim()
                .parse()
                .map_err(|_| "CRYPTOX_AUTH_ATTEMPTS_PER_MINUTE: ожидается число")?,
            None => defaults.auth_attempts_per_minute,
        };
        Ok(Self {
            bind,
            options: StateOptions {
                storage: Some(StorageOptions { path, root_key }),
                demo_accounts: flag("CRYPTOX_DEMO_ACCOUNTS"),
                diagnostics: flag("CRYPTOX_ENABLE_DIAGNOSTICS"),
                trust_proxy: flag("CRYPTOX_TRUST_PROXY"),
                e2ee_preview: flag("CRYPTOX_ENABLE_E2EE_PREVIEW"),
                auth_attempts_per_minute,
                ..defaults
            },
        })
    }
}

fn default_key_path(db: &Path) -> PathBuf {
    let mut name = db.as_os_str().to_owned();
    name.push(".key");
    PathBuf::from(name)
}

fn parse_key(raw: &str) -> Option<[u8; 32]> {
    let raw = raw.trim();
    if raw.len() != 64 || !raw.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let mut key = [0u8; 32];
    for (slot, pair) in key.iter_mut().zip((0..64).step_by(2)) {
        *slot = u8::from_str_radix(raw.get(pair..pair + 2)?, 16).ok()?;
    }
    Some(key)
}

/// Читает ключ из файла. Новый создается только вместе с новой базой: к существующей он не подойдет.
fn load_or_create_key(file: &Path, db: &Path) -> Result<[u8; 32], String> {
    match fs::read_to_string(file) {
        Ok(raw) => {
            return parse_key(&raw)
                .ok_or_else(|| format!("файл ключа {} поврежден", file.display()));
        }
        Err(e) if e.kind() == ErrorKind::NotFound => {}
        Err(e) => return Err(format!("файл ключа {} не читается: {e}", file.display())),
    }
    if db.exists() {
        return Err(format!(
            "база {} есть, а ключа к ней нет. Верните файл {} или задайте CRYPTOX_STORAGE_KEY",
            db.display(),
            file.display()
        ));
    }
    let mut key = [0u8; 32];
    OsRng.fill_bytes(&mut key);
    let mut open = OpenOptions::new();
    open.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut open, 0o600);
    open.open(file)
        .and_then(|mut out| {
            out.write_all(to_hex(&key).as_bytes())?;
            out.sync_all()
        })
        .map_err(|e| format!("не удалось создать файл ключа {}: {e}", file.display()))?;
    Ok(key)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn key_is_created_once_and_never_replaced_for_existing_db() {
        let dir = tempfile::tempdir().unwrap();
        let db = dir.path().join("a.redb");
        let load = || {
            let path = db.to_str().unwrap().to_string();
            ServerConfig::load(|name| (name == "CRYPTOX_DB_PATH").then(|| path.clone()))
        };
        let first = load().unwrap().options.storage.unwrap().root_key;
        assert_ne!(first, [0u8; 32]);
        assert_eq!(load().unwrap().options.storage.unwrap().root_key, first);

        fs::write(&db, b"data").unwrap();
        fs::remove_file(default_key_path(&db)).unwrap();
        assert!(load().is_err());
        assert!(!default_key_path(&db).exists());
    }

    #[test]
    fn risky_options_are_off_by_default() {
        let config =
            ServerConfig::load(|n| (n == "CRYPTOX_STORAGE_KEY").then(|| "ab".repeat(32))).unwrap();
        assert!(config.bind.ip().is_loopback());
        assert!(!config.options.demo_accounts);
        assert!(!config.options.diagnostics);
        assert!(!config.options.trust_proxy);
        assert!(ServerConfig::load(|n| (n == "CRYPTOX_STORAGE_KEY").then(|| "zz".into())).is_err());
    }
}

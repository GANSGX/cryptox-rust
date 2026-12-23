//! Настройки сервера из переменных окружения.

use crate::{
    secrets::{ServerSecrets, is_beside_database},
    state::{StateOptions, StorageOptions},
};
use std::{net::SocketAddr, path::PathBuf};

const DEFAULT_BIND: &str = "127.0.0.1:8080";
const DEFAULT_DB: &str = "cryptox_enterprise.redb";

pub struct ServerConfig {
    pub bind: SocketAddr,
    /// Внутренний адрес со статусом и метриками.
    pub admin_bind: Option<SocketAddr>,
    pub options: StateOptions,
}

/// Где лежат база и секреты.
pub struct DataPaths {
    pub db: PathBuf,
    pub secrets: PathBuf,
    /// Папку выбрал владелец сервера, а не программа.
    is_chosen: bool,
}

fn value(lookup: &impl Fn(&str) -> Option<String>, name: &str) -> Option<String> {
    lookup(name).filter(|v| !v.trim().is_empty())
}

impl DataPaths {
    pub fn load(lookup: impl Fn(&str) -> Option<String>) -> Self {
        let get = |name: &str| value(&lookup, name);
        let db = PathBuf::from(get("CRYPTOX_DB_PATH").unwrap_or_else(|| DEFAULT_DB.to_string()));
        // `CREDENTIALS_DIRECTORY` задает systemd
        let chosen = get("CRYPTOX_SECRETS_DIR").or_else(|| get("CREDENTIALS_DIRECTORY"));
        Self {
            is_chosen: chosen.is_some(),
            secrets: chosen.map_or_else(|| db.with_extension("secrets"), PathBuf::from),
            db,
        }
    }

    /// Доступный извне сервер не запускается, если ключи лежат рядом с базой.
    fn check_separation(&self, bind: SocketAddr) -> Result<(), String> {
        if bind.ip().is_loopback() {
            return Ok(());
        }
        if !self.is_chosen {
            return Err(
                "CRYPTOX_SECRETS_DIR: укажите папку для ключей сервера отдельно от базы"
                    .to_string(),
            );
        }
        if is_beside_database(&self.secrets, &self.db) {
            return Err(format!(
                "папка ключей {} лежит рядом с базой, их украдут вместе. Перенесите ее",
                self.secrets.display()
            ));
        }
        Ok(())
    }
}

impl ServerConfig {
    /// `lookup` отдает значение переменной, поэтому настройки проверяются тестами без окружения.
    pub fn load(lookup: impl Fn(&str) -> Option<String>) -> Result<Self, String> {
        let get = |name: &str| value(&lookup, name);
        let flag = |name: &str| get(name).is_some_and(|v| v.trim() == "1");
        let bind: SocketAddr = get("CRYPTOX_BIND")
            .unwrap_or_else(|| DEFAULT_BIND.to_string())
            .trim()
            .parse()
            .map_err(|_| format!("CRYPTOX_BIND: ожидается адрес вида {DEFAULT_BIND}"))?;
        let admin_bind = get("CRYPTOX_ADMIN_BIND")
            .map(|raw| raw.trim().parse())
            .transpose()
            .map_err(|_| "CRYPTOX_ADMIN_BIND: ожидается адрес вида 127.0.0.1:9090")?;
        let paths = DataPaths::load(&lookup);
        paths.check_separation(bind)?;
        let defaults = StateOptions::new(StorageOptions {
            secrets: ServerSecrets::load_or_create(&paths.secrets, &paths.db)?,
            path: paths.db,
        });
        let auth_attempts_per_minute = match get("CRYPTOX_AUTH_ATTEMPTS_PER_MINUTE") {
            Some(raw) => raw
                .trim()
                .parse()
                .map_err(|_| "CRYPTOX_AUTH_ATTEMPTS_PER_MINUTE: ожидается число")?,
            None => defaults.auth_attempts_per_minute,
        };
        let user_storage_bytes = match get("CRYPTOX_USER_STORAGE_MB") {
            Some(raw) => raw
                .trim()
                .parse::<u64>()
                .ok()
                .and_then(|megabytes| megabytes.checked_mul(1024 * 1024))
                .ok_or("CRYPTOX_USER_STORAGE_MB: ожидается число мегабайт")?,
            None => defaults.user_storage_bytes,
        };
        Ok(Self {
            bind,
            admin_bind,
            options: StateOptions {
                diagnostics: flag("CRYPTOX_ENABLE_DIAGNOSTICS"),
                trust_proxy: flag("CRYPTOX_TRUST_PROXY"),
                auth_attempts_per_minute,
                user_storage_bytes,
                ..defaults
            },
        })
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn risky_options_are_off_and_a_public_server_needs_separate_keys() {
        let root = tempfile::tempdir().unwrap();
        let path = |name: &str| root.path().join(name).to_str().unwrap().to_string();
        let db = path("data/a.redb");
        std::fs::create_dir(root.path().join("data")).unwrap();
        let load = |bind: &str, secrets: Option<String>| {
            ServerConfig::load(|name| match name {
                "CRYPTOX_DB_PATH" => Some(db.clone()),
                "CRYPTOX_BIND" => Some(bind.to_string()),
                "CRYPTOX_SECRETS_DIR" => secrets.clone(),
                _ => None,
            })
        };
        let local = load("127.0.0.1:1", None).unwrap();
        assert!(!local.options.diagnostics && !local.options.trust_proxy);
        assert!(load("0.0.0.0:1", None).is_err());
        assert!(load("0.0.0.0:1", Some(path("data/keys"))).is_err());
        assert!(load("0.0.0.0:1", Some(path("keys"))).is_ok());
    }
}

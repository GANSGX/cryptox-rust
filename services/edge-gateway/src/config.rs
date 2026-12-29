//! Настройки сервера из переменных окружения.

use crate::{
    backups::BackupOptions,
    places::Places,
    secrets::{ServerSecrets, is_beside_database},
    state::{StateOptions, StorageOptions},
};
use embedded_page::OwnHosts;
use std::{
    net::SocketAddr,
    path::{Path, PathBuf},
};

const DEFAULT_BIND: &str = "127.0.0.1:8080";
const DEFAULT_BACKUP_HOURS: u32 = 24;
const DEFAULT_BACKUPS_KEPT: u32 = 7;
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
    /// Папка резервных копий, если они включены.
    pub backups: Option<PathBuf>,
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
            backups: get("CRYPTOX_BACKUP_DIR").map(PathBuf::from),
            is_chosen: chosen.is_some(),
            secrets: chosen.map_or_else(|| db.with_extension("secrets"), PathBuf::from),
            db,
        }
    }

    /// Копия вместе с ключами к ней открывает всю базу.
    fn check_backups(&self) -> Result<(), String> {
        let Some(dir) = &self.backups else {
            return Ok(());
        };
        if is_beside_database(&self.secrets, &dir.join("copy")) {
            return Err("CRYPTOX_BACKUP_DIR: ключи сервера лежат в папке копий".to_string());
        }
        if is_beside_database(dir, &self.db) {
            tracing::warn!("копии лежат рядом с базой: перенесите их на другой диск");
        }
        Ok(())
    }

    /// Доступный извне сервер не запускается, если ключи лежат рядом с базой.
    fn check_separation(&self, is_public: bool) -> Result<(), String> {
        if !is_public {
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
        let number = |name: &str| {
            get(name)
                .map(|raw| raw.trim().parse::<u32>())
                .transpose()
                .ok()
                .filter(|n| *n != Some(0))
                .ok_or_else(|| format!("{name}: ожидается целое число больше нуля"))
        };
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
        let trust_proxy = flag("CRYPTOX_TRUST_PROXY");
        // За прокси сервер виден из сети, даже если сам слушает только 127.0.0.1
        paths.check_separation(trust_proxy || !bind.ip().is_loopback())?;
        paths.check_backups()?;
        let backup_dir = paths.backups;
        let defaults = StateOptions::new(StorageOptions {
            secrets: ServerSecrets::load_or_create(&paths.secrets, &paths.db)?,
            path: paths.db,
        });
        let auth_attempts_per_minute = number("CRYPTOX_AUTH_ATTEMPTS_PER_MINUTE")?
            .unwrap_or(defaults.auth_attempts_per_minute);
        let megabytes = |name: &str, default: u64| {
            number(name).map(|set| set.map_or(default, |mb| u64::from(mb) * 1024 * 1024))
        };
        let user_storage_bytes = megabytes("CRYPTOX_USER_STORAGE_MB", defaults.user_storage_bytes)?;
        let user_messages_bytes =
            megabytes("CRYPTOX_USER_MESSAGES_MB", defaults.user_messages_bytes)?;
        let min_free_bytes = megabytes("CRYPTOX_MIN_FREE_MB", defaults.min_free_bytes)?;
        let registrations_per_hour =
            number("CRYPTOX_REGISTRATIONS_PER_HOUR")?.unwrap_or(defaults.registrations_per_hour);
        let every_hours = number("CRYPTOX_BACKUP_HOURS")?.unwrap_or(DEFAULT_BACKUP_HOURS);
        let keep = number("CRYPTOX_BACKUP_KEEP")?.unwrap_or(DEFAULT_BACKUPS_KEPT);
        let backups = backup_dir.map(|dir| BackupOptions {
            dir,
            every_ms: u64::from(every_hours) * 60 * 60 * 1_000,
            keep: keep as usize,
        });
        let places = Places::open(
            get("CRYPTOX_CITY_DB").as_deref().map(Path::new),
            get("CRYPTOX_VPN_LIST").as_deref().map(Path::new),
        );
        Ok(Self {
            bind,
            admin_bind,
            options: StateOptions {
                diagnostics: flag("CRYPTOX_ENABLE_DIAGNOSTICS"),
                admin_hosts: OwnHosts::new(&get("CRYPTOX_ADMIN_HOSTS").unwrap_or_default()),
                trust_proxy,
                auth_attempts_per_minute,
                user_storage_bytes,
                user_messages_bytes,
                min_free_bytes,
                registrations_per_hour,
                backups,
                places,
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
        let start = |bind: &str, secrets: Option<String>, proxy: Option<String>| {
            ServerConfig::load(|name| match name {
                "CRYPTOX_TRUST_PROXY" => proxy.clone(),
                "CRYPTOX_DB_PATH" => Some(db.clone()),
                "CRYPTOX_BIND" => Some(bind.to_string()),
                "CRYPTOX_SECRETS_DIR" => secrets.clone(),
                _ => None,
            })
        };
        let load = |bind: &str, secrets| start(bind, secrets, None);
        let proxied = |secrets| start("127.0.0.1:1", secrets, Some("1".to_string()));
        assert!(proxied(None).is_err());
        assert!(proxied(Some(path("proxied"))).unwrap().options.trust_proxy);
        let local = load("127.0.0.1:1", None).unwrap();
        assert!(!local.options.diagnostics && !local.options.trust_proxy);
        assert!(load("0.0.0.0:1", None).is_err());
        assert!(load("0.0.0.0:1", Some(path("data/keys"))).is_err());
        assert!(load("0.0.0.0:1", Some(path("keys"))).is_ok());
    }

    #[test]
    fn backups_are_configured_apart_from_the_keys() {
        let root = tempfile::tempdir().unwrap();
        let path = |name: &str| root.path().join(name).to_str().unwrap().to_string();
        let load = |dir: &str, hours: &str| {
            ServerConfig::load(|name| match name {
                "CRYPTOX_DB_PATH" => Some(path("a.redb")),
                "CRYPTOX_SECRETS_DIR" => Some(path("safe/keys")),
                "CRYPTOX_BACKUP_DIR" => Some(path(dir)),
                "CRYPTOX_BACKUP_HOURS" => Some(hours.to_string()),
                _ => None,
            })
        };
        let backups = load("copies", "6").unwrap().options.backups.unwrap();
        assert_eq!((backups.every_ms, backups.keep), (6 * 3_600_000, 7));
        for (dir, hours) in [("safe", "6"), ("copies", "0"), ("copies", "often")] {
            assert!(load(dir, hours).is_err(), "{dir} {hours}");
        }
    }
}

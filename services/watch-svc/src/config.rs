//! Настройки из окружения.

use embedded_page::OwnHosts;
use std::{net::SocketAddr, path::PathBuf};

pub struct TelegramConfig {
    pub api: String,
    pub token: String,
    pub chat: String,
}

pub struct Config {
    /// Страница статуса для всех.
    pub public_bind: SocketAddr,
    /// Дашборд. Наружу его открывать нельзя.
    pub admin_bind: SocketAddr,
    /// Под какими именами открывается дашборд.
    pub admin_hosts: OwnHosts,
    pub messenger: String,
    pub messenger_admin: String,
    pub db: PathBuf,
    pub prometheus: Option<String>,
    pub loki: Option<String>,
    pub tempo: Option<String>,
    pub telegram: Option<TelegramConfig>,
    /// Отчет последнего `just check`.
    pub checks: PathBuf,
}

impl Config {
    /// `lookup` отдает значение переменной, поэтому настройки проверяются тестами без окружения.
    pub fn load(lookup: impl Fn(&str) -> Option<String>) -> Result<Self, String> {
        let get = |name: &str| {
            lookup(name)
                .map(|value| value.trim().to_string())
                .filter(|value| !value.is_empty())
        };
        let address = |name: &str, default: &str| {
            get(name)
                .unwrap_or_else(|| default.to_string())
                .parse::<SocketAddr>()
                .map_err(|_| format!("{name}: ожидается адрес вида {default}"))
        };
        let url = |name: &str| {
            let Some(url) = get(name) else {
                return Ok(None);
            };
            if url.starts_with("http://") || url.starts_with("https://") {
                Ok(Some(url.trim_end_matches('/').to_string()))
            } else {
                Err(format!("{name}: ожидается адрес с http://"))
            }
        };
        let or = |url: Option<String>, default: &str| url.unwrap_or_else(|| default.to_string());
        let token = match get("CRYPTOX_TELEGRAM_TOKEN_FILE") {
            // В файле ключ не виден в списке процессов и истории команд
            Some(file) => Some(
                std::fs::read_to_string(file)
                    .map_err(|e| format!("CRYPTOX_TELEGRAM_TOKEN_FILE: {e}"))?
                    .trim()
                    .to_string(),
            ),
            None => get("CRYPTOX_TELEGRAM_TOKEN"),
        };
        let telegram = match (token, get("CRYPTOX_TELEGRAM_CHAT")) {
            (Some(token), Some(chat)) => Some(TelegramConfig {
                api: or(url("CRYPTOX_TELEGRAM_API")?, "https://api.telegram.org"),
                token,
                chat,
            }),
            (None, None) => None,
            _ => {
                return Err(
                    "для Telegram нужны и ключ бота CRYPTOX_TELEGRAM_TOKEN_FILE, и CRYPTOX_TELEGRAM_CHAT"
                        .to_string(),
                );
            }
        };
        Ok(Self {
            public_bind: address("CRYPTOX_STATUS_BIND", "127.0.0.1:8090")?,
            admin_bind: address("CRYPTOX_WATCH_BIND", "127.0.0.1:9091")?,
            admin_hosts: OwnHosts::new(&get("CRYPTOX_WATCH_HOSTS").unwrap_or_default()),
            messenger: or(url("CRYPTOX_WATCH_URL")?, "http://127.0.0.1:8080"),
            messenger_admin: or(url("CRYPTOX_WATCH_ADMIN_URL")?, "http://127.0.0.1:9090"),
            db: get("CRYPTOX_WATCH_DB")
                .unwrap_or_else(|| "data/watch.redb".to_string())
                .into(),
            prometheus: url("CRYPTOX_PROMETHEUS_URL")?,
            loki: url("CRYPTOX_LOKI_URL")?,
            tempo: url("CRYPTOX_TEMPO_URL")?,
            telegram,
            checks: get("CRYPTOX_CHECKS_FILE")
                .unwrap_or_else(|| "target/check/result.json".to_string())
                .into(),
        })
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn load(pairs: &[(&str, &str)]) -> Result<Config, String> {
        Config::load(|name| {
            let found = pairs.iter().find(|(key, _)| *key == name);
            found.map(|(_, value)| (*value).to_string())
        })
    }

    #[test]
    fn works_without_any_settings_and_only_on_this_computer() {
        let config = load(&[("CRYPTOX_LOKI_URL", "  ")]).unwrap();
        assert!(config.public_bind.ip().is_loopback() && config.admin_bind.ip().is_loopback());
        assert!(config.loki.is_none() && config.telegram.is_none());
    }

    #[test]
    fn mistakes_name_the_setting() {
        for (pairs, name) in [
            (vec![("CRYPTOX_STATUS_BIND", "8090")], "CRYPTOX_STATUS_BIND"),
            (
                vec![("CRYPTOX_TEMPO_URL", "tempo:3200")],
                "CRYPTOX_TEMPO_URL",
            ),
            (
                vec![("CRYPTOX_TELEGRAM_TOKEN", "1:a")],
                "CRYPTOX_TELEGRAM_CHAT",
            ),
            (
                vec![("CRYPTOX_TELEGRAM_TOKEN_FILE", "/no/such")],
                "TOKEN_FILE",
            ),
        ] {
            let error = load(&pairs).err().unwrap();
            assert!(error.contains(name), "{error}");
        }
    }

    #[test]
    fn the_bot_key_is_read_from_a_file() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("token");
        std::fs::write(&file, "12:abc\n").unwrap();
        let config = load(&[
            ("CRYPTOX_TELEGRAM_TOKEN_FILE", file.to_str().unwrap()),
            ("CRYPTOX_TELEGRAM_CHAT", "7"),
            ("CRYPTOX_LOKI_URL", "http://localhost:9391/"),
        ])
        .unwrap();
        let telegram = config.telegram.unwrap();
        assert_eq!(
            (telegram.token.as_str(), telegram.chat.as_str()),
            ("12:abc", "7")
        );
        assert_eq!(config.loki.unwrap(), "http://localhost:9391");
    }
}

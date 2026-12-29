//! Что известно об устройстве, которое пришло на сервер: браузер, система, модель и адрес.
//!
//! О браузере рассказывает сам клиент. Поэтому в название попадают только слова отсюда и числа,
//! а модель проходит через строгий набор символов.

use axum::http::{HeaderMap, header};
use std::net::IpAddr;

/// Что сервер просит у браузера. Отвечают Chrome, Edge и другие на их основе, и только по HTTPS.
pub const ASKED_HINTS: &str = "Sec-CH-UA-Platform-Version, Sec-CH-UA-Model";

/// Порядок важен: почти все браузеры называют себя еще и `Chrome`, а `Chrome` еще и `Safari`.
const BROWSERS: [(&str, &str); 14] = [
    ("YaBrowser/", "Яндекс Браузер"),
    ("Edg/", "Edge"),
    ("EdgA/", "Edge"),
    ("EdgiOS/", "Edge"),
    ("OPR/", "Opera"),
    ("OPT/", "Opera"),
    ("Vivaldi/", "Vivaldi"),
    ("SamsungBrowser/", "Samsung Internet"),
    ("Firefox/", "Firefox"),
    ("FxiOS/", "Firefox"),
    ("CriOS/", "Chrome"),
    ("Chromium/", "Chromium"),
    ("Chrome/", "Chrome"),
    // После `Safari/` стоит номер движка, а версия самого браузера отдельно
    ("Safari/", "Safari"),
];

/// `Android` стоит раньше `Linux`: он называет себя и так, и так.
const SYSTEMS: [(&str, &str); 7] = [
    ("iPhone", "iPhone"),
    ("iPad", "iPad"),
    ("Android", "Android"),
    ("Windows", "Windows"),
    ("CrOS", "ChromeOS"),
    ("Macintosh", "Mac"),
    ("Linux", "Linux"),
];

const MAX_VERSION_DIGITS: usize = 4;
const MAX_MODEL_LEN: usize = 40;
/// С этой версии платформы Chrome считает систему Windows 11, меньшие номера у Windows 10.
const WINDOWS_11: u32 = 13;

/// Пустое поле значит «узнать не удалось».
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Visit {
    /// Например «Chrome 143, Windows 11».
    pub name: String,
    /// Например «Pixel 9». Ее сообщают только телефоны на Android.
    pub model: String,
    pub address: String,
}

impl Visit {
    #[must_use]
    pub fn new(headers: &HeaderMap, address: Option<IpAddr>) -> Self {
        Self {
            name: device_name(headers),
            model: model(headers),
            ..Self::from_address(address)
        }
    }

    /// Открывая WebSocket, браузер рассказывает о себе меньше обычного, поэтому оттуда берется
    /// только адрес.
    #[must_use]
    pub fn from_address(address: Option<IpAddr>) -> Self {
        Self {
            address: address.map_or_else(String::new, |ip| ip.to_canonical().to_string()),
            ..Self::default()
        }
    }
}

fn text<'a>(headers: &'a HeaderMap, name: &str) -> &'a str {
    headers
        .get(name)
        .and_then(|value| value.to_str().ok())
        .unwrap_or_default()
}

/// Первое число версии сразу после метки: `Chrome/143.0` дает `143`.
fn version_after<'a>(agent: &'a str, mark: &str) -> Option<&'a str> {
    let (_, rest) = agent.split_once(mark)?;
    let end = rest
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(rest.len());
    (1..=MAX_VERSION_DIGITS)
        .contains(&end)
        .then(|| &rest[..end])
}

fn with_version(name: &str, version: Option<&str>) -> String {
    version.map_or_else(|| name.to_string(), |version| format!("{name} {version}"))
}

fn browser(agent: &str) -> Option<String> {
    let (mark, name) = BROWSERS.iter().find(|(mark, _)| agent.contains(mark))?;
    let version_mark = if *name == "Safari" { "Version/" } else { mark };
    Some(with_version(name, version_after(agent, version_mark)))
}

/// Версию системы браузеры в `User-Agent` давно не пишут или пишут одну и ту же. Поэтому она
/// берется из отдельного заголовка, а без него только у Firefox на Android.
fn system(agent: &str, headers: &HeaderMap) -> Option<String> {
    let (_, name) = SYSTEMS.iter().find(|(mark, _)| agent.contains(mark))?;
    let told = version_after(text(headers, "sec-ch-ua-platform-version"), "\"");
    let version = match *name {
        "Windows" => told
            .and_then(|version| version.parse::<u32>().ok())
            .filter(|version| *version > 0)
            .map(|version| if version >= WINDOWS_11 { "11" } else { "10" }),
        "Android" if agent.contains("Firefox/") => version_after(agent, "Android "),
        "Android" => told,
        _ => None,
    };
    Some(with_version(name, version))
}

fn device_name(headers: &HeaderMap) -> String {
    let agent = text(headers, header::USER_AGENT.as_str());
    let known = [browser(agent), system(agent, headers)];
    known.into_iter().flatten().collect::<Vec<_>>().join(", ")
}

fn model(headers: &HeaderMap) -> String {
    let model = text(headers, "sec-ch-ua-model").trim_matches('"').trim();
    let is_plain = |c: char| c.is_ascii_alphanumeric() || " -_+.()".contains(c);
    if model.len() <= MAX_MODEL_LEN && model.chars().all(is_plain) {
        model.to_string()
    } else {
        String::new()
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use axum::http::{HeaderName, HeaderValue};

    const WINDOWS: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0.0.0 Safari/537.36";
    const PHONE: &str = "Mozilla/5.0 (Linux; Android 10; K) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0.0.0 Mobile Safari/537.36";

    fn visit(agent: &'static str, hints: &[(&'static str, &'static str)]) -> Visit {
        let mut headers = HeaderMap::new();
        headers.insert(header::USER_AGENT, HeaderValue::from_static(agent));
        for (name, value) in hints {
            headers.insert(
                HeaderName::from_static(name),
                HeaderValue::from_static(value),
            );
        }
        Visit::new(&headers, None)
    }

    fn name(agent: &'static str) -> String {
        visit(agent, &[]).name
    }

    #[test]
    fn browsers_that_pretend_to_be_others_are_recognized() {
        const EDGE: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0.0.0 Safari/537.36 Edg/141.0.0.0";
        const YANDEX: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0.0.0 YaBrowser/25.8.0.0 Safari/537.36";
        const IPHONE: &str = "Mozilla/5.0 (iPhone; CPU iPhone OS 18_6 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/26.1 Mobile/15E148 Safari/604.1";
        const FIREFOX: &str =
            "Mozilla/5.0 (X11; Linux x86_64; rv:142.0) Gecko/20100101 Firefox/142.0";
        const FIREFOX_PHONE: &str =
            "Mozilla/5.0 (Android 16; Mobile; rv:142.0) Gecko/142.0 Firefox/142.0";
        assert_eq!(name(WINDOWS), "Chrome 140, Windows");
        assert_eq!(name(EDGE), "Edge 141, Windows");
        assert_eq!(name(YANDEX), "Яндекс Браузер 25, Mac");
        // Android 10 пишут все телефоны с Chrome, какой бы ни была система на самом деле
        assert_eq!(name(PHONE), "Chrome 140, Android");
        assert_eq!(name(IPHONE), "Safari 26, iPhone");
        assert_eq!(name(FIREFOX), "Firefox 142, Linux");
        assert_eq!(name(FIREFOX_PHONE), "Firefox 142, Android 16");
    }

    #[test]
    fn hints_reveal_the_real_system_and_the_model() {
        let windows = |version| visit(WINDOWS, &[("sec-ch-ua-platform-version", version)]).name;
        assert_eq!(windows("\"19.0.0\""), "Chrome 140, Windows 11");
        assert_eq!(windows("\"13.0.0\""), "Chrome 140, Windows 11");
        assert_eq!(windows("\"10.0.0\""), "Chrome 140, Windows 10");
        assert_eq!(windows("\"0.3.0\""), "Chrome 140, Windows");

        let phone = visit(
            PHONE,
            &[
                ("sec-ch-ua-platform-version", "\"16.0.0\""),
                ("sec-ch-ua-model", "\"Pixel 9\""),
            ],
        );
        assert_eq!(phone.name, "Chrome 140, Android 16");
        assert_eq!(phone.model, "Pixel 9");
    }

    #[test]
    fn a_client_cannot_write_its_own_text_into_the_list() {
        assert_eq!(name("<b>Support</b> Windows"), "Windows");
        assert_eq!(name("Chrome/99999999 Windows"), "Chrome, Windows");
        assert_eq!(name("Chrome/Support Windows"), "Chrome, Windows");
        assert_eq!(name("curl/8.0"), "");
        assert_eq!(Visit::new(&HeaderMap::new(), None), Visit::default());
        for model in [
            "\"<b>me</b>\"",
            "\"a, b\"",
            "\"0123456789 0123456789 0123456789 0123456789\"",
        ] {
            assert_eq!(visit(PHONE, &[("sec-ch-ua-model", model)]).model, "");
        }
    }

    #[test]
    fn one_address_is_always_written_the_same_way() {
        let written = |ip: &str| Visit::from_address(Some(ip.parse().unwrap())).address;
        assert_eq!(written("::ffff:203.0.113.24"), "203.0.113.24");
        assert_eq!(written("203.0.113.24"), "203.0.113.24");
        assert_eq!(written("2001:DB8:0::1"), "2001:db8::1");
    }
}

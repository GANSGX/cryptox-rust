//! Как назвать устройство в списке входов: браузер и система из заголовка `User-Agent`.
//!
//! Сам заголовок присылает клиент, поэтому в список попадают только названия отсюда. Версию
//! Windows по нему не узнать: браузеры давно пишут одну и ту же.

use axum::http::{HeaderMap, header};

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

fn find(agent: &str, names: &[(&str, &'static str)]) -> Option<&'static str> {
    names
        .iter()
        .find(|(mark, _)| agent.contains(mark))
        .map(|(_, name)| *name)
}

/// Например «Chrome, Windows». Пусто, если узнать не удалось.
#[must_use]
pub fn device_name(headers: &HeaderMap) -> String {
    let agent = headers
        .get(header::USER_AGENT)
        .and_then(|value| value.to_str().ok())
        .unwrap_or_default();
    let known = [find(agent, &BROWSERS), find(agent, &SYSTEMS)];
    known.into_iter().flatten().collect::<Vec<_>>().join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::HeaderValue;

    fn name(agent: &'static str) -> String {
        let mut headers = HeaderMap::new();
        headers.insert(header::USER_AGENT, HeaderValue::from_static(agent));
        device_name(&headers)
    }

    #[test]
    fn browsers_that_pretend_to_be_others_are_recognized() {
        const WINDOWS: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0.0.0 Safari/537.36";
        const EDGE: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0.0.0 Safari/537.36 Edg/140.0.0.0";
        const YANDEX: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0.0.0 YaBrowser/25.8.0.0 Safari/537.36";
        const PHONE: &str = "Mozilla/5.0 (Linux; Android 10; K) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0.0.0 Mobile Safari/537.36";
        const IPHONE: &str = "Mozilla/5.0 (iPhone; CPU iPhone OS 18_6 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.6 Mobile/15E148 Safari/604.1";
        const FIREFOX: &str =
            "Mozilla/5.0 (X11; Linux x86_64; rv:142.0) Gecko/20100101 Firefox/142.0";
        assert_eq!(name(WINDOWS), "Chrome, Windows");
        assert_eq!(name(EDGE), "Edge, Windows");
        assert_eq!(name(YANDEX), "Яндекс Браузер, Mac");
        assert_eq!(name(PHONE), "Chrome, Android");
        assert_eq!(name(IPHONE), "Safari, iPhone");
        assert_eq!(name(FIREFOX), "Firefox, Linux");
    }

    #[test]
    fn nothing_from_the_header_itself_gets_into_the_name() {
        assert_eq!(name("<b>Support</b> Windows"), "Windows");
        assert_eq!(name("curl/8.0"), "");
        assert_eq!(device_name(&HeaderMap::new()), "");
    }
}

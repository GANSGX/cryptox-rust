//! Страница, встроенная в программу. Выполняются только ее собственные скрипты.

mod own_hosts;

pub use own_hosts::{OwnHosts, only_own_hosts};

use axum::{
    http::{HeaderMap, HeaderValue, StatusCode, header},
    response::{Html, IntoResponse, Response},
};
use base64::{Engine, engine::general_purpose::STANDARD};
use sha2::{Digest, Sha256};

pub struct Page {
    html: &'static str,
    etag: String,
    csp: String,
}

/// Хэши встроенных скриптов страницы: выполнятся только они, внедренный код браузер отвергнет.
///
/// Браузер считает хэш после замены всех переносов строк на `\n`, а Git в Windows кладет файлы
/// с `\r\n`. Без такой же замены здесь браузер отверг бы и наш скрипт.
fn script_hashes(html: &str) -> String {
    let html = html.replace("\r\n", "\n").replace('\r', "\n");
    let mut sources = String::new();
    let mut rest = html.as_str();
    while let Some(start) = rest.find("<script") {
        rest = &rest[start..];
        let (Some(open), Some(close)) = (rest.find('>'), rest.find("</script>")) else {
            break;
        };
        if open < close {
            let digest = Sha256::digest(&rest.as_bytes()[open + 1..close]);
            sources.push_str(&format!(" 'sha256-{}'", STANDARD.encode(digest)));
        }
        rest = &rest[close + "</script>".len()..];
    }
    sources
}

#[must_use]
pub fn etag_of(content: &[u8]) -> String {
    format!("\"{}\"", blake3::hash(content).to_hex())
}

#[must_use]
pub fn is_cached(headers: &HeaderMap, etag: &str) -> bool {
    headers
        .get(header::IF_NONE_MATCH)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.contains(etag.trim_matches('"')))
}

impl Page {
    #[must_use]
    pub fn new(html: &'static str) -> Self {
        Self {
            html,
            etag: etag_of(html.as_bytes()),
            csp: format!(
                "default-src 'none'; script-src{} 'wasm-unsafe-eval'; style-src 'unsafe-inline'; \
                 img-src 'self' data: blob:; media-src 'self' blob:; font-src data:; \
                 connect-src 'self'; base-uri 'none'; form-action 'self'; frame-ancestors 'none'",
                script_hashes(html)
            ),
        }
    }

    #[must_use]
    pub fn respond(&self, headers: &HeaderMap) -> Response {
        let mut resp = if is_cached(headers, &self.etag) {
            StatusCode::NOT_MODIFIED.into_response()
        } else {
            Html(self.html).into_response()
        };
        for (name, value) in [
            (header::ETAG, &self.etag),
            (header::CONTENT_SECURITY_POLICY, &self.csp),
        ] {
            if let Ok(value) = HeaderValue::from_str(value) {
                resp.headers_mut().insert(name, value);
            }
        }
        resp.headers_mut()
            .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-cache"));
        resp
    }

    #[must_use]
    pub fn csp(&self) -> &str {
        &self.csp
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_inline_script_is_listed_in_csp() {
        let page = Page::new("<script>a</script><p></p><script type=\"module\">b</script>");
        assert_eq!(page.csp().matches("'sha256-").count(), 2, "{}", page.csp());
        assert!(!page.csp().contains("'unsafe-eval'"));
        assert_eq!(
            script_hashes("<script>a"),
            "",
            "недописанный скрипт не выполнится"
        );
    }

    #[test]
    fn an_unchanged_page_is_not_sent_again() {
        let page = Page::new("<p></p>");
        let first = page.respond(&HeaderMap::new());
        assert_eq!(first.status(), StatusCode::OK);
        let mut headers = HeaderMap::new();
        headers.insert(header::IF_NONE_MATCH, first.headers()[header::ETAG].clone());
        assert_eq!(page.respond(&headers).status(), StatusCode::NOT_MODIFIED);
    }

    #[test]
    fn script_hash_does_not_depend_on_line_endings() {
        let unix = script_hashes("<script>\nlet a;\n</script>");
        assert_eq!(script_hashes("<script>\r\nlet a;\r\n</script>"), unix);
        assert_eq!(script_hashes("<script>\rlet a;\r</script>"), unix);
    }
}

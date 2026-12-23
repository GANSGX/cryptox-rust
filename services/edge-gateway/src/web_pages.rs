//! Веб-страницы, встроенные в сервер, и заголовки безопасности.

use axum::{
    extract::Request,
    http::{HeaderMap, HeaderValue, StatusCode, header},
    middleware::Next,
    response::{Html, IntoResponse, Response},
};
use base64::{Engine, engine::general_purpose::STANDARD};
use sha2::{Digest, Sha256};
use std::sync::LazyLock;

struct Page {
    html: &'static str,
    etag: String,
    csp: String,
}

/// Хэши встроенных скриптов страницы: выполнятся только они, внедренный код браузер отвергнет.
fn script_hashes(html: &str) -> String {
    let mut sources = String::new();
    let mut rest = html;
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

impl Page {
    fn new(html: &'static str) -> Self {
        Self {
            html,
            etag: format!("\"{}\"", blake3::hash(html.as_bytes()).to_hex()),
            csp: format!(
                "default-src 'none'; script-src{}; style-src 'unsafe-inline'; \
                 img-src 'self' data: blob:; media-src 'self' blob:; font-src data:; \
                 connect-src 'self'; base-uri 'none'; form-action 'self'; frame-ancestors 'none'",
                script_hashes(html)
            ),
        }
    }

    fn respond(&self, headers: &HeaderMap) -> Response {
        let is_cached = headers
            .get(header::IF_NONE_MATCH)
            .and_then(|v| v.to_str().ok())
            .is_some_and(|v| v.contains(self.etag.trim_matches('"')));
        let mut resp = if is_cached {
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
}

static MESSENGER: LazyLock<Page> = LazyLock::new(|| Page::new(include_str!("ui.html")));
static STATUS: LazyLock<Page> = LazyLock::new(|| Page::new(include_str!("status_ui.html")));

/// Мессенджер и экран входа: это одно приложение, экран выбирает оно само.
pub async fn serve_messenger(headers: HeaderMap) -> Response {
    MESSENGER.respond(&headers)
}

pub async fn serve_status(headers: HeaderMap) -> Response {
    STATUS.respond(&headers)
}

pub async fn security_headers(req: Request, next: Next) -> Response {
    let mut resp = next.run(req).await;
    let headers = resp.headers_mut();
    for (name, value) in [
        (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
        (header::X_FRAME_OPTIONS, "DENY"),
        (header::REFERRER_POLICY, "no-referrer"),
    ] {
        headers.insert(name, HeaderValue::from_static(value));
    }
    headers.insert(
        "permissions-policy",
        HeaderValue::from_static("microphone=(self), camera=(), geolocation=()"),
    );
    headers.insert(
        "cross-origin-opener-policy",
        HeaderValue::from_static("same-origin"),
    );
    // Переписка не должна оставаться в кэше браузера и прокси
    headers
        .entry(header::CACHE_CONTROL)
        .or_insert(HeaderValue::from_static("no-store"));
    resp
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_inline_script_is_listed_in_csp() {
        for page in [&MESSENGER, &STATUS] {
            assert!(page.csp.contains("'sha256-"), "{}", page.csp);
            assert!(!page.csp.contains("unsafe-eval"));
        }
        let hashes = script_hashes("<script>a</script><p></p><script type=\"module\">b</script>");
        assert_eq!(hashes.matches("sha256-").count(), 2);
    }
}

//! Веб-страницы, встроенные в сервер, и заголовки безопасности.

use crate::{cookies::is_https, state::GatewayState, visit::ASKED_HINTS};
use axum::{
    extract::{Request, State},
    http::{HeaderMap, HeaderValue, StatusCode, header},
    middleware::Next,
    response::{IntoResponse, Response},
};
use embedded_page::{Page, etag_of, is_cached};
use std::sync::{Arc, LazyLock};

static MESSENGER: LazyLock<Page> = LazyLock::new(|| Page::new(include_str!("ui.html")));

/// Мессенджер и экран входа: это одно приложение, экран выбирает оно само.
pub async fn serve_messenger(headers: HeaderMap) -> Response {
    MESSENGER.respond(&headers)
}

/// Модуль шифрования для браузера.
pub async fn serve_e2ee_module(headers: HeaderMap) -> Response {
    static MODULE: &[u8] = include_bytes!("e2ee.wasm");
    static ETAG: LazyLock<String> = LazyLock::new(|| etag_of(MODULE));
    let mut resp = if is_cached(&headers, &ETAG) {
        StatusCode::NOT_MODIFIED.into_response()
    } else {
        ([(header::CONTENT_TYPE, "application/wasm")], MODULE).into_response()
    };
    if let Ok(etag) = HeaderValue::from_str(&ETAG) {
        resp.headers_mut().insert(header::ETAG, etag);
    }
    resp.headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-cache"));
    resp
}

pub async fn security_headers(
    State(state): State<Arc<GatewayState>>,
    req: Request,
    next: Next,
) -> Response {
    let is_https = is_https(state.trust_proxy, req.headers());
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
    headers.insert("accept-ch", HeaderValue::from_static(ASKED_HINTS));
    if is_https {
        // Дальше браузер сам открывает сайт только по HTTPS
        headers.insert(
            header::STRICT_TRANSPORT_SECURITY,
            HeaderValue::from_static("max-age=31536000"),
        );
    }
    // Переписка не должна оставаться в кэше браузера и прокси
    headers
        .entry(header::CACHE_CONTROL)
        .or_insert(HeaderValue::from_static("no-store"));
    resp
}

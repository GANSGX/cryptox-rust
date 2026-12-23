//! Cookie сервера. Скриптам и чужим сайтам они недоступны.
//!
//! По HTTPS имя получает приставку `__Host-`: такую cookie не может подложить ни соседний
//! поддомен, ни страница, открытая без шифрования.

use crate::state::GatewayState;
use axum::{
    http::{HeaderMap, HeaderValue, header},
    response::Response,
};

const SECURE_PREFIX: &str = "__Host-";

/// Как пришел запрос. О HTTPS сообщает прокси, поэтому без доверия к нему заголовок не читается.
#[derive(Clone, Copy)]
pub struct Cookies {
    is_https: bool,
}

impl Cookies {
    #[must_use]
    pub fn for_request(state: &GatewayState, headers: &HeaderMap) -> Self {
        Self {
            is_https: is_https(state.trust_proxy, headers),
        }
    }

    const fn prefix(self) -> &'static str {
        if self.is_https { SECURE_PREFIX } else { "" }
    }

    #[must_use]
    pub fn read(self, headers: &HeaderMap, name: &str) -> Option<String> {
        headers
            .get_all(header::COOKIE)
            .iter()
            .filter_map(|v| v.to_str().ok())
            .flat_map(|v| v.split(';'))
            .filter_map(|pair| pair.trim().split_once('='))
            .find(|(key, _)| key.strip_prefix(self.prefix()) == Some(name))
            .map(|(_, value)| value.to_string())
    }

    /// Добавляет `Set-Cookie`. Нулевой срок удаляет cookie в браузере.
    pub fn write(self, resp: &mut Response, name: &str, value: &str, ttl_ms: u64) {
        let cookie = format!(
            "{}{name}={value}; Path=/; HttpOnly; SameSite=Strict; Max-Age={}{}",
            self.prefix(),
            ttl_ms / 1000,
            if self.is_https { "; Secure" } else { "" }
        );
        if let Ok(value) = HeaderValue::from_str(&cookie) {
            resp.headers_mut().append(header::SET_COOKIE, value);
        }
    }
}

#[must_use]
pub fn is_https(trust_proxy: bool, headers: &HeaderMap) -> bool {
    trust_proxy
        && headers
            .get("x-forwarded-proto")
            .is_some_and(|v| v.as_bytes().eq_ignore_ascii_case(b"https"))
}

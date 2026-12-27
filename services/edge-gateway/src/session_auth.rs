//! Проверка владельца запроса (`AuthSession`) по cookie входа.
//!
//! Имя пользователя всегда берется из сессии, а не из тела запроса.

use crate::{
    cookies::Cookies,
    ops::{announce_devices, run_blocking},
    session_registry::{SESSION_ABSOLUTE_TTL_MS, SessionKey, SessionRegistry},
    state::GatewayState,
};
use axum::{
    Json,
    extract::{FromRequestParts, State},
    http::{HeaderMap, StatusCode, header, request::Parts},
    response::{IntoResponse, Response},
};
use std::sync::Arc;

const SESSION_COOKIE: &str = "cryptox_session";
pub const SESSION_REQUIRED_MESSAGE: &str = "Сессия истекла, войдите снова";

fn session_key(state: &GatewayState, headers: &HeaderMap) -> Option<SessionKey> {
    Cookies::for_request(state, headers)
        .read(headers, SESSION_COOKIE)
        .map(|token| SessionRegistry::key_for(&token))
}

/// Браузерный запрос с чужого сайта отклоняется. Клиенты без `Origin` (не браузеры) проходят.
#[must_use]
pub fn is_same_origin(headers: &HeaderMap) -> bool {
    let Some(origin) = headers.get(header::ORIGIN) else {
        return true;
    };
    let host = headers.get(header::HOST).and_then(|h| h.to_str().ok());
    let authority = origin
        .to_str()
        .ok()
        .and_then(|o| o.split_once("://"))
        .map(|(_, authority)| authority);
    matches!((authority, host), (Some(a), Some(h)) if a.eq_ignore_ascii_case(h))
}

/// Отдает браузеру токен новой сессии.
pub fn set_session_cookie(cookies: Cookies, resp: &mut Response, token: &str) {
    cookies.write(resp, SESSION_COOKIE, token, SESSION_ABSOLUTE_TTL_MS);
}

/// Подтвержденный владелец запроса. Наличие этого аргумента в обработчике закрывает маршрут.
#[derive(Clone, Debug)]
pub struct AuthSession {
    pub username: String,
    pub key: SessionKey,
}

impl AuthSession {
    #[must_use]
    pub fn from_headers(state: &GatewayState, headers: &HeaderMap) -> Option<Self> {
        if !is_same_origin(headers) {
            return None;
        }
        let key = session_key(state, headers)?;
        let now_ms = GatewayState::now_ms();
        let username = state.sessions.resolve(&key, now_ms)?;
        if !state.accounts.contains_key(&username) {
            return None;
        }
        state.refresh_service_token(&username, now_ms);
        Some(Self { username, key })
    }

    /// Совпадает ли имя из тела запроса с владельцем сессии.
    #[must_use]
    pub fn owns(&self, state: &GatewayState, claimed: &str) -> bool {
        state.resolve_identifier(claimed) == self.username
    }
}

impl FromRequestParts<Arc<GatewayState>> for AuthSession {
    type Rejection = (StatusCode, Json<serde_json::Value>);

    async fn from_request_parts(
        parts: &mut Parts,
        state: &Arc<GatewayState>,
    ) -> Result<Self, Self::Rejection> {
        Self::from_headers(state, &parts.headers).ok_or_else(|| {
            (
                StatusCode::UNAUTHORIZED,
                Json(serde_json::json!({ "error": SESSION_REQUIRED_MESSAGE })),
            )
        })
    }
}

/// `POST /api/auth/logout`: завершает текущую сессию.
pub async fn api_auth_logout(
    State(state): State<Arc<GatewayState>>,
    headers: HeaderMap,
) -> Response {
    if !is_same_origin(&headers) {
        return StatusCode::FORBIDDEN.into_response();
    }
    if let Some(key) = session_key(&state, &headers) {
        let revoked = run_blocking(&state, move |state| {
            let owner = state.sessions.resolve(&key, GatewayState::now_ms());
            state.sessions.revoke(&key);
            if let Some(username) = owner {
                announce_devices(state, &username);
            }
        });
        let revoked = revoked.await;
        if revoked.is_err() {
            return StatusCode::SERVICE_UNAVAILABLE.into_response();
        }
    }
    let mut resp = StatusCode::NO_CONTENT.into_response();
    Cookies::for_request(&state, &headers).write(&mut resp, SESSION_COOKIE, "", 0);
    resp
}

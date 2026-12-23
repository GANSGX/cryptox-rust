//! Проверка владельца запроса (`AuthSession`) по cookie входа.
//!
//! Cookie `HttpOnly; SameSite=Strict` недоступна скриптам и чужим сайтам.
//! Имя пользователя всегда берется из сессии, а не из тела запроса.

use crate::{
    session_registry::{SESSION_ABSOLUTE_TTL_MS, SessionKey, SessionRegistry},
    state::{ClientDeviceEnclave, GatewayState},
};
use axum::{
    Json,
    extract::{FromRequestParts, State},
    http::{HeaderMap, HeaderValue, StatusCode, header, request::Parts},
    response::{IntoResponse, Response},
};
use cryptox_proto::SignedSessionToken;
use std::sync::{Arc, PoisonError};

pub const SESSION_COOKIE: &str = "cryptox_session";
pub const SESSION_REQUIRED_MESSAGE: &str = "Сессия истекла, войдите снова";
/// Внутренний токен сервисов продлевается, когда до его истечения остается меньше часа.
const SERVICE_TOKEN_REFRESH_MARGIN_MS: u64 = 60 * 60 * 1000;

fn session_key_from_headers(headers: &HeaderMap) -> Option<SessionKey> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(';'))
        .filter_map(|pair| pair.trim().split_once('='))
        .find(|(name, _)| *name == SESSION_COOKIE)
        .map(|(_, token)| SessionRegistry::key_for(token))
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

/// Добавляет `Set-Cookie`. `None` удаляет cookie в браузере.
pub fn set_session_cookie(resp: &mut Response, req_headers: &HeaderMap, token: Option<&str>) {
    let max_age = if token.is_some() {
        SESSION_ABSOLUTE_TTL_MS / 1000
    } else {
        0
    };
    let is_https = req_headers
        .get("x-forwarded-proto")
        .is_some_and(|v| v.as_bytes().eq_ignore_ascii_case(b"https"));
    let secure = if is_https { "; Secure" } else { "" };
    let cookie = format!(
        "{SESSION_COOKIE}={}; Path=/; HttpOnly; SameSite=Strict; Max-Age={max_age}{secure}",
        token.unwrap_or_default()
    );
    if let Ok(value) = HeaderValue::from_str(&cookie) {
        resp.headers_mut().append(header::SET_COOKIE, value);
    }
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
        let key = session_key_from_headers(headers)?;
        let now_ms = GatewayState::now_ms();
        let username = state.sessions.resolve(&key, now_ms)?;
        if !state.client_enclaves.contains_key(&username) {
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

/// Ответ на попытку действовать от чужого имени.
pub fn foreign_account_response() -> (StatusCode, Json<serde_json::Value>) {
    (
        StatusCode::FORBIDDEN,
        Json(serde_json::json!({ "error": "Нет доступа к чужому аккаунту" })),
    )
}

/// `POST /api/auth/logout`: завершает текущую сессию.
pub async fn api_auth_logout(
    State(state): State<Arc<GatewayState>>,
    headers: HeaderMap,
) -> Response {
    if !is_same_origin(&headers) {
        return StatusCode::FORBIDDEN.into_response();
    }
    if let Some(key) = session_key_from_headers(&headers) {
        state.sessions.revoke(&key);
    }
    let mut resp = StatusCode::NO_CONTENT.into_response();
    set_session_cookie(&mut resp, &headers, None);
    resp
}

impl ClientDeviceEnclave {
    /// Текущий внутренний токен для вызовов сервисов.
    #[must_use]
    pub fn active_token(&self) -> SignedSessionToken {
        self.service_token
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

impl GatewayState {
    /// Продлевает 24-часовой внутренний токен, иначе через сутки работы сервера чаты перестают открываться.
    pub fn refresh_service_token(&self, username: &str, now_ms: u64) {
        let Some(enclave) = self.enclave(username) else {
            return;
        };
        let deadline = now_ms.saturating_add(SERVICE_TOKEN_REFRESH_MARGIN_MS);
        if enclave.active_token().expires_at_ms > deadline {
            return;
        }
        if let Ok(token) = self.gateway.auth_service().mint_restored_session_token(
            self.tenant_id,
            enclave.identity.user_id(),
            enclave.identity.device_id(),
            now_ms,
        ) {
            *enclave
                .service_token
                .write()
                .unwrap_or_else(PoisonError::into_inner) = token;
        }
    }
}

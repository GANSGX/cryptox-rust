//! JSON-маршруты входа, регистрации и восстановления пароля.

use crate::{
    client_wire_auth::run_public_op,
    rate_limit::ClientAddr,
    session_auth::{is_same_origin, set_session_cookie},
    state::GatewayState,
};
use axum::{
    Json,
    extract::State,
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
};
use cryptox_proto::{ClientWireOp, ClientWireRequestProto};
use serde::Deserialize;
use std::sync::Arc;

/// Общий ответ JSON-маршрутов входа.
async fn json_auth_response(
    state: &Arc<GatewayState>,
    addr: ClientAddr,
    headers: &HeaderMap,
    req: ClientWireRequestProto,
    ok_status: StatusCode,
    err_status: StatusCode,
) -> Response {
    if !is_same_origin(headers) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let (body, token) = run_public_op(state, addr, req).await;
    let Some(token) = token else {
        return (
            err_status,
            Json(serde_json::json!({ "error": body.error_message })),
        )
            .into_response();
    };
    let mut resp = (
        ok_status,
        Json(serde_json::json!({
            "username": body.username,
            "display_name": body.display_name,
            "recovery_key": body.recovery_key,
            "vault_version": body.vault_version,
        })),
    )
        .into_response();
    set_session_cookie(&mut resp, headers, Some(&token));
    resp
}

#[derive(Deserialize)]
pub struct RegisterReqDto {
    pub username: String,
    pub display_name: String,
    #[serde(default)]
    pub email: String,
    #[serde(default)]
    pub password: String,
}

pub async fn api_register_user(
    State(state): State<Arc<GatewayState>>,
    addr: ClientAddr,
    headers: HeaderMap,
    Json(req): Json<RegisterReqDto>,
) -> Response {
    let wire = ClientWireRequestProto {
        op: ClientWireOp::Register as i32,
        caller_username: req.username,
        display_name: req.display_name,
        email: req.email,
        password: req.password,
        ..ClientWireRequestProto::default()
    };
    let (ok, err) = (StatusCode::CREATED, StatusCode::BAD_REQUEST);
    json_auth_response(&state, addr, &headers, wire, ok, err).await
}

#[derive(Deserialize)]
pub struct AuthLoginReqDto {
    pub username: String,
    #[serde(default)]
    pub password: String,
}

pub async fn api_auth_login(
    State(state): State<Arc<GatewayState>>,
    addr: ClientAddr,
    headers: HeaderMap,
    Json(req): Json<AuthLoginReqDto>,
) -> Response {
    let wire = ClientWireRequestProto {
        op: ClientWireOp::Login as i32,
        caller_username: req.username,
        password: req.password,
        ..ClientWireRequestProto::default()
    };
    let (ok, err) = (StatusCode::OK, StatusCode::UNAUTHORIZED);
    json_auth_response(&state, addr, &headers, wire, ok, err).await
}

#[derive(Deserialize)]
pub struct AuthRecoverPasswordReqDto {
    pub username: String,
    pub recovery_key: String,
    pub new_password: String,
}

pub async fn api_auth_recover_password(
    State(state): State<Arc<GatewayState>>,
    addr: ClientAddr,
    headers: HeaderMap,
    Json(req): Json<AuthRecoverPasswordReqDto>,
) -> Response {
    let wire = ClientWireRequestProto {
        op: ClientWireOp::RecoverPassword as i32,
        caller_username: req.username,
        recovery_key: req.recovery_key,
        password: req.new_password,
        ..ClientWireRequestProto::default()
    };
    let (ok, err) = (StatusCode::OK, StatusCode::UNAUTHORIZED);
    json_auth_response(&state, addr, &headers, wire, ok, err).await
}

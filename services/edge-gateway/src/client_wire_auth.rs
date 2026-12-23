//! Входная точка `POST /rpc/v1/client-wire`.
//!
//! Без сессии доступны только операции входа. Для остальных имя вызывающего
//! подставляется из сессии, поэтому подделать его в теле запроса нельзя.

use crate::{
    ops::{error_response, execute, execute_public, run_blocking},
    rate_limit::ClientAddr,
    session_auth::{AuthSession, SESSION_REQUIRED_MESSAGE, is_same_origin, set_session_cookie},
    state::GatewayState,
};
use axum::{
    body::Bytes,
    extract::State,
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
};
use cryptox_proto::{ClientWireOp, ClientWireRequestProto, ClientWireResponseProto};
use prost::Message;
use std::sync::Arc;

/// Операции, которые можно использовать для перебора или массовой регистрации. Завершение входа
/// сюда не входит: оно возможно только после посчитанного начала.
const fn is_limited(op: ClientWireOp) -> bool {
    matches!(
        op,
        ClientWireOp::StartLogin
            | ClientWireOp::StartRegister
            | ClientWireOp::FinishRegister
            | ClientWireOp::SsoLogin
    )
}

/// Выполняет операцию входа. Второе значение: токен новой сессии.
async fn run_public_op(
    state: &Arc<GatewayState>,
    addr: ClientAddr,
    op: ClientWireOp,
    req: ClientWireRequestProto,
) -> (ClientWireResponseProto, Option<String>) {
    if is_limited(op) && !addr.may_attempt(state) {
        let busy = error_response("Слишком много попыток. Подождите минуту");
        return (busy, None);
    }
    run_blocking(state, move |state| {
        let outcome = execute_public(state, req);
        let token = outcome
            .signed_in
            .map(|username| state.sessions.issue(&username, GatewayState::now_ms()));
        (outcome.response, token)
    })
    .await
    .unwrap_or_else(|e| (error_response(e), None))
}

/// Выполняет операцию вошедшего пользователя.
async fn run_session_op(
    state: &Arc<GatewayState>,
    session: AuthSession,
    mut req: ClientWireRequestProto,
) -> ClientWireResponseProto {
    req.caller_username = session.username;
    run_blocking(state, move |state| execute(state, &req))
        .await
        .unwrap_or_else(error_response)
}

fn proto_response(status: StatusCode, body: &ClientWireResponseProto) -> Response {
    (
        status,
        [(header::CONTENT_TYPE, "application/x-protobuf")],
        body.encode_to_vec(),
    )
        .into_response()
}

pub async fn api_client_wire_protobuf(
    State(state): State<Arc<GatewayState>>,
    addr: ClientAddr,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    if !is_same_origin(&headers) {
        return proto_response(
            StatusCode::FORBIDDEN,
            &error_response("Запрос с другого сайта отклонен"),
        );
    }
    let Ok(req) = ClientWireRequestProto::decode(body.as_ref()) else {
        return proto_response(
            StatusCode::OK,
            &error_response("Ошибка декодирования бинарного Protobuf пакета"),
        );
    };

    if let Some(op) = ClientWireOp::try_from_proto(req.op).filter(|op| op.is_public()) {
        let (body, token) = run_public_op(&state, addr, op, req).await;
        let mut resp = proto_response(StatusCode::OK, &body);
        if let Some(token) = token {
            set_session_cookie(&mut resp, &headers, Some(&token));
        }
        return resp;
    }

    let session = AuthSession::from_headers(&state, &headers).filter(|s| {
        // Вкладка другого аккаунта не должна незаметно действовать от имени текущего
        req.caller_username.trim().is_empty() || s.owns(&state, &req.caller_username)
    });
    let Some(session) = session else {
        return proto_response(
            StatusCode::UNAUTHORIZED,
            &error_response(SESSION_REQUIRED_MESSAGE),
        );
    };
    proto_response(StatusCode::OK, &run_session_op(&state, session, req).await)
}

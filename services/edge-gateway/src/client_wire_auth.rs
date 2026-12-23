//! Входная точка `POST /rpc/v1/client-wire`.
//!
//! Без сессии доступны только операции входа. Для остальных имя вызывающего
//! подставляется из сессии, поэтому подделать его в теле запроса нельзя.

use crate::{
    cookies::Cookies,
    device_cookie::{DEVICE_COOKIE, DEVICE_COOKIE_TTL_MS},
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

/// Cookie, которые получает браузер после входа.
struct SignedIn {
    session: String,
    device: String,
}

/// Выполняет операцию входа. `device`: cookie устройства из запроса.
async fn run_public_op(
    state: &Arc<GatewayState>,
    addr: ClientAddr,
    op: ClientWireOp,
    req: ClientWireRequestProto,
    device: Option<String>,
) -> (ClientWireResponseProto, Option<SignedIn>) {
    if is_limited(op) && !addr.may_attempt(state) {
        let busy = error_response("Слишком много попыток. Подождите минуту");
        return (busy, None);
    }
    run_blocking(state, move |state| {
        let outcome = execute_public(state, req, device.as_deref());
        let signed_in = outcome.signed_in.map(|username| SignedIn {
            session: state.sessions.issue(&username, GatewayState::now_ms()),
            device: state.device_marks.issue(&username),
        });
        (outcome.response, signed_in)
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
        let cookies = Cookies::for_request(&state, &headers);
        let device = cookies.read(&headers, DEVICE_COOKIE);
        let (body, signed_in) = run_public_op(&state, addr, op, req, device).await;
        let mut resp = proto_response(StatusCode::OK, &body);
        if let Some(SignedIn { session, device }) = signed_in {
            set_session_cookie(cookies, &mut resp, &session);
            cookies.write(&mut resp, DEVICE_COOKIE, &device, DEVICE_COOKIE_TTL_MS);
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

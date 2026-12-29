//! Входная точка `POST /rpc/v1/client-wire`.
//!
//! Без сессии доступны только операции входа. Для остальных имя вызывающего
//! подставляется из сессии, поэтому подделать его в теле запроса нельзя.

use crate::{
    cookies::Cookies,
    device_cookie::{DEVICE_COOKIE, DEVICE_COOKIE_TTL_MS},
    limits::ClientAddr,
    ops::{
        SignedIn, announce_devices, error_response, execute, execute_public, record_login,
        run_blocking,
    },
    session_auth::{AuthSession, SESSION_REQUIRED_MESSAGE, is_same_origin, set_session_cookie},
    session_registry::SessionRegistry,
    state::GatewayState,
    telemetry::{Outcome, watch_failure},
    visit::Visit,
};
use axum::{
    body::Bytes,
    extract::State,
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
};
use cryptox_proto::{ClientWireOp, ClientWireRequestProto, ClientWireResponseProto};
use prost::Message;
use std::{future::Future, sync::Arc, time::Instant};
use tracing::Instrument;

const TOO_MANY_ATTEMPTS: &str = "Слишком много попыток. Подождите минуту";
const TOO_MANY_REQUESTS: &str = "Слишком много запросов. Подождите немного";

const PASSWORD_REPLACED: &str = "Пароль только что сменили, войдите с новым";

/// Cookie, которые получает браузер после входа.
struct NewCookies {
    session: String,
    device: String,
}

/// Что браузер сообщил о себе, начиная вход.
struct Browser {
    /// Cookie устройства, с которого в аккаунт уже входили.
    mark: Option<String>,
    visit: Visit,
}

/// Открывает сессию. `None`: пароль сменили, пока человек входил.
fn open_session(state: &GatewayState, who: &SignedIn, visit: &Visit) -> Option<NewCookies> {
    let now_ms = GatewayState::now_ms();
    let is_announced = !who.is_registration;
    let session = (state.sessions).issue(&who.username, visit, is_announced, now_ms);
    // Проверка идет после выдачи: сброс пароля либо виден здесь, либо закроет сессию сам
    let is_current = who.password.is_none_or(|version| {
        let auth = state.gateway.auth_service();
        auth.is_current(state.tenant_id, &who.username, version)
    });
    if !is_current {
        state.sessions.revoke(&SessionRegistry::key_for(&session));
        return None;
    }
    if is_announced {
        let key = SessionRegistry::key_for(&session);
        record_login(state, &who.username, &key, visit, now_ms);
    }
    announce_devices(state, &who.username);
    Some(NewCookies {
        session,
        device: state.device_marks.issue(&who.username),
    })
}

type Reply = (ClientWireResponseProto, Option<NewCookies>);

/// Измеряет операцию и начинает ее путь в трассировке.
async fn measured<T>(
    state: &GatewayState,
    op: Option<ClientWireOp>,
    work: impl Future<Output = (T, Outcome)>,
) -> T {
    let label = op.map_or("other", ClientWireOp::label);
    let span = tracing::info_span!("operation", op = label, outcome = tracing::field::Empty);
    let started = Instant::now();
    let (reply, outcome) = work.instrument(span.clone()).await;
    span.record("outcome", outcome.label());
    state.operations.record(op, outcome, started.elapsed());
    reply
}

/// Работает вне потоков сети. Ответ с ошибкой еще не сбой: чаще это отказ по делу.
async fn run_op(
    state: &Arc<GatewayState>,
    work: impl FnOnce(&GatewayState) -> Reply + Send + 'static,
) -> (Reply, Outcome) {
    match run_blocking(state, move |state| watch_failure(|| work(state))).await {
        Ok((reply, true)) => (reply, Outcome::Failed),
        Ok((reply, false)) if reply.0.ok => (reply, Outcome::Done),
        Ok((reply, false)) => (reply, Outcome::Refused),
        Err(e) => ((error_response(e), None), Outcome::Failed),
    }
}

/// Выполняет операцию входа.
async fn run_public_op(
    state: &Arc<GatewayState>,
    addr: ClientAddr,
    op: ClientWireOp,
    req: ClientWireRequestProto,
    browser: Browser,
) -> (Reply, Outcome) {
    if !addr.may_call(state, op) {
        return ((error_response(TOO_MANY_ATTEMPTS), None), Outcome::Limited);
    }
    run_op(state, move |state| {
        let outcome = execute_public(state, req, browser.mark.as_deref());
        let Some(who) = outcome.signed_in else {
            return (outcome.response, None);
        };
        match open_session(state, &who, &browser.visit) {
            Some(cookies) => (outcome.response, Some(cookies)),
            None => (error_response(PASSWORD_REPLACED), None),
        }
    })
    .await
}

/// Выполняет операцию вошедшего пользователя.
async fn run_session_op(
    state: &Arc<GatewayState>,
    session: AuthSession,
    mut req: ClientWireRequestProto,
) -> (Reply, Outcome) {
    if !state
        .limits
        .allow_user(&session.username, &req, GatewayState::now_ms())
    {
        return ((error_response(TOO_MANY_REQUESTS), None), Outcome::Limited);
    }
    req.caller_username = session.username;
    let key = session.key;
    run_op(state, move |state| (execute(state, &key, &req), None)).await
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

    let op = ClientWireOp::try_from_proto(req.op);
    let visit = Visit::new(&headers, addr.ip());
    if let Some(op) = op.filter(|op| op.is_public()) {
        let cookies = Cookies::for_request(&state, &headers);
        let browser = Browser {
            mark: cookies.read(&headers, DEVICE_COOKIE),
            visit,
        };
        let work = run_public_op(&state, addr, op, req, browser);
        let (body, signed_in) = measured(&state, Some(op), work).await;
        let mut resp = proto_response(StatusCode::OK, &body);
        if let Some(NewCookies { session, device }) = signed_in {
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
    state.sessions.note_visit(&session.key, &visit);
    let (body, _) = measured(&state, op, run_session_op(&state, session, req)).await;
    proto_response(StatusCode::OK, &body)
}

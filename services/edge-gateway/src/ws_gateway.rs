//! WebSocket-шлюз: пускает только с действующей сессией и отдает сокету события его владельца.

use crate::{
    event_hub::resync_event,
    limits::ClientAddr,
    session_auth::AuthSession,
    state::{Account, GatewayState},
    visit::Visit,
};
use axum::{
    extract::{
        State,
        ws::{Message as WsMessage, WebSocket, WebSocketUpgrade},
    },
    http::StatusCode,
    response::{IntoResponse, Response},
};
use cryptox_proto::ClientWireWsEventProto;
use prost::Message;
use std::{sync::Arc, time::Duration};
use tokio::{
    sync::broadcast::error::RecvError,
    time::{Instant, sleep_until, timeout},
};

/// Проверка сессии заодно шлет `Ping`, чтобы оборванное соединение не числилось «в сети».
const SESSION_RECHECK_INTERVAL: Duration = Duration::from_secs(15);
const DEAD_PEER_TIMEOUT: Duration = Duration::from_secs(50);
const MAX_SOCKETS_PER_USER: usize = 32;
/// Поток событий не поместился в очередь. Клиент получит одно событие вместо всех, но не чаще:
/// в ответ он перечитывает чаты.
const CATCH_UP_PAUSE: Duration = Duration::from_secs(1);
/// Клиент, который столько не читает, отключается: после переподключения он догонит историю.
const SEND_TIMEOUT: Duration = Duration::from_secs(10);
const MAX_FRAME_BYTES: usize = 4 * 1024;

pub async fn ws_upgrade_handler(
    session: AuthSession,
    addr: ClientAddr,
    ws: WebSocketUpgrade,
    State(state): State<Arc<GatewayState>>,
) -> Response {
    let opened = state
        .active_ws_connections
        .get(&session.username)
        .map_or(0, |count| *count);
    if opened >= MAX_SOCKETS_PER_USER {
        return StatusCode::TOO_MANY_REQUESTS.into_response();
    }
    state
        .sessions
        .note_visit(&session.key, &Visit::from_address(addr.ip()));
    ws.max_message_size(MAX_FRAME_BYTES)
        .on_upgrade(move |socket| handle_ws_connection(socket, state, session))
        .into_response()
}

fn touch_presence(state: &GatewayState, username: &str) {
    let now_ms = GatewayState::now_ms();
    state
        .last_seen_by_username
        .insert(username.to_string(), now_ms);
    if let Some(account) = state.account(username) {
        let _ = state
            .gateway
            .presence_service()
            .heartbeat_online(&account.active_token(), now_ms);
    }
}

/// Пока значение живо, пользователь считается подключенным. Снимается и при аварийном
/// завершении задачи, иначе человек навсегда остался бы «в сети».
struct Connection<'a> {
    state: &'a GatewayState,
    username: &'a str,
}

impl<'a> Connection<'a> {
    /// `None`, если у человека уже слишком много соединений.
    fn open(state: &'a GatewayState, username: &'a str) -> Option<Self> {
        let is_first = {
            let mut count = state
                .active_ws_connections
                .entry(username.to_string())
                .or_insert(0);
            if *count >= MAX_SOCKETS_PER_USER {
                return None;
            }
            *count += 1;
            *count == 1
        };
        touch_presence(state, username);
        if is_first {
            state.publish_presence(username, "online");
        }
        Some(Self { state, username })
    }
}

impl Drop for Connection<'_> {
    fn drop(&mut self) {
        let (state, username) = (self.state, self.username);
        state
            .last_seen_by_username
            .insert(username.to_string(), GatewayState::now_ms());
        let was_last = state
            .active_ws_connections
            .remove_if_mut(username, |_, count| {
                *count = count.saturating_sub(1);
                *count == 0
            })
            .is_some();
        if was_last {
            state.publish_presence(username, "offline");
        }
    }
}

/// Отправитель берется из сессии, поле `sender` из кадра игнорируется. «Печатает» видят только
/// те, с кем уже есть переписка.
fn handle_client_event(state: &GatewayState, frame: &[u8], username: &str) {
    let Ok(event) = ClientWireWsEventProto::decode(frame) else {
        return;
    };
    if !state.limits.allow_signal(username, GatewayState::now_ms()) {
        return;
    }
    match event.event_type.as_str() {
        "presence_online" => touch_presence(state, username),
        "typing" | "recording_voice" => {
            let knows = |account: Arc<Account>| account.has_partner(&event.recipient);
            if state.account(username).is_some_and(knows) {
                state.events.publish_signal(
                    &event.event_type,
                    username,
                    &event.recipient,
                    event.wire_bytes_len,
                );
            }
        }
        _ => {}
    }
}

fn is_session_alive(state: &GatewayState, session: &AuthSession) -> bool {
    let now_ms = GatewayState::now_ms();
    if state.sessions.resolve(&session.key, now_ms).is_none() {
        return false;
    }
    state.refresh_service_token(&session.username, now_ms);
    true
}

async fn handle_ws_connection(
    mut socket: WebSocket,
    state: Arc<GatewayState>,
    session: AuthSession,
) {
    let username = session.username.as_str();
    let mut events = state.events.subscribe(username);
    let Some(connection) = Connection::open(&state, username) else {
        return;
    };
    let mut recheck = tokio::time::interval(SESSION_RECHECK_INTERVAL);
    let mut last_heard = Instant::now();
    let mut catch_up_at: Option<Instant> = None;

    loop {
        let outbound = tokio::select! {
            _ = recheck.tick() => {
                if last_heard.elapsed() > DEAD_PEER_TIMEOUT {
                    break;
                }
                Some(WsMessage::Ping(bytes::Bytes::new()))
            }
            incoming = socket.recv() => {
                last_heard = Instant::now();
                match incoming {
                    Some(Ok(WsMessage::Binary(frame))) => {
                        if !is_session_alive(&state, &session) {
                            break;
                        }
                        handle_client_event(&state, &frame, username);
                        None
                    }
                    Some(Ok(WsMessage::Close(_)) | Err(_)) | None => break,
                    Some(Ok(_)) => None,
                }
            }
            event = events.recv(), if catch_up_at.is_none() => match event {
                Ok(raw) => Some(WsMessage::Binary(raw)),
                Err(RecvError::Lagged(_)) => {
                    catch_up_at = Some(Instant::now() + CATCH_UP_PAUSE);
                    None
                }
                Err(RecvError::Closed) => break,
            },
            () = sleep_until(catch_up_at.unwrap_or_else(Instant::now)), if catch_up_at.is_some() => {
                catch_up_at = None;
                // Сначала новая подписка: иначе событие, пришедшее между шагами, потерялось бы
                events = events.resubscribe();
                Some(WsMessage::Binary(resync_event(username)))
            }
        };

        // После выхода или сброса пароля открытый сокет не должен получать новые события
        if !is_session_alive(&state, &session) {
            break;
        }
        if let Some(msg) = outbound
            && !matches!(timeout(SEND_TIMEOUT, socket.send(msg)).await, Ok(Ok(())))
        {
            break;
        }
    }

    drop(connection);
    drop(events);
    state.events.release(username);
}

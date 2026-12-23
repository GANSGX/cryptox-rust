//! WebSocket-шлюз: пускает только с действующей сессией и отдает сокету события его владельца.

use crate::{session_auth::AuthSession, state::GatewayState};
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
    time::{Instant, timeout},
};

/// Проверка сессии заодно шлет `Ping`, чтобы оборванное соединение не числилось «в сети».
const SESSION_RECHECK_INTERVAL: Duration = Duration::from_secs(15);
const DEAD_PEER_TIMEOUT: Duration = Duration::from_secs(50);
/// Больше событий «печатает» за секунду от одного сокета не рассылается.
const MAX_CLIENT_SIGNALS_PER_SEC: u32 = 20;
const MAX_SOCKETS_PER_USER: usize = 32;
/// Клиент, который столько не читает, отключается: после переподключения он догонит историю.
const SEND_TIMEOUT: Duration = Duration::from_secs(10);
const MAX_FRAME_BYTES: usize = 4 * 1024;

pub async fn ws_upgrade_handler(
    session: AuthSession,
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
    ws.max_message_size(MAX_FRAME_BYTES)
        .on_upgrade(move |socket| handle_ws_connection(socket, state, session))
        .into_response()
}

struct SignalLimiter {
    window_start_ms: u64,
    used: u32,
}

impl SignalLimiter {
    fn allow(&mut self, now_ms: u64) -> bool {
        if now_ms.saturating_sub(self.window_start_ms) >= 1000 {
            self.window_start_ms = now_ms;
            self.used = 0;
        }
        self.used = self.used.saturating_add(1);
        self.used <= MAX_CLIENT_SIGNALS_PER_SEC
    }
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

/// Отправитель берется из сессии, поле `sender` из кадра игнорируется.
fn handle_client_event(
    state: &GatewayState,
    frame: &[u8],
    username: &str,
    limiter: &mut SignalLimiter,
) {
    let Ok(event) = ClientWireWsEventProto::decode(frame) else {
        return;
    };
    match event.event_type.as_str() {
        "presence_online" => touch_presence(state, username),
        "typing" | "recording_voice" if limiter.allow(GatewayState::now_ms()) => {
            state.events.publish_to(
                &[&event.recipient],
                &event.event_type,
                username,
                &event.recipient,
                event.wire_bytes_len,
            );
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
    let mut limiter = SignalLimiter {
        window_start_ms: 0,
        used: 0,
    };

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
                        handle_client_event(&state, &frame, username, &mut limiter);
                        None
                    }
                    Some(Ok(WsMessage::Close(_)) | Err(_)) | None => break,
                    Some(Ok(_)) => None,
                }
            }
            event = events.recv() => match event {
                Ok(raw) => Some(WsMessage::Binary(raw)),
                // Часть событий потеряна: закрываем сокет, при переподключении клиент догонит историю
                Err(RecvError::Lagged(_) | RecvError::Closed) => break,
            },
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

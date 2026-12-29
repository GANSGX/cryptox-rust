//! Операции клиентского протокола `client-wire`.
//!
//! Имя вызывающего в запросе уже проверено в `client_wire_auth`. Операции синхронные
//! (диск и криптография), поэтому выполняются вне потоков обслуживания сети.

mod chat;
mod chat_keys;
mod devices;
mod directory;
mod display_name;
mod history;
mod key_log;
mod login;
mod login_notices;
mod media;
mod message_changes;
mod password_change;
mod private_data;
mod profile;
mod receipts;
mod register;
mod send;

pub use devices::announce as announce_devices;
pub use login_notices::record as record_login;
pub use media::purge_stale_uploads;

use crate::{
    disk_space::{DISK_IS_FULL, needs_space},
    session_registry::SessionKey,
    state::{Account, GatewayState},
    telemetry::note_failure,
};
use auth_vault_svc::CredentialsVersion;
use cryptox_proto::{ClientWireOp, ClientWireRequestProto, ClientWireResponseProto};
use std::sync::Arc;

pub type OpResult = Result<ClientWireResponseProto, String>;

/// Результат операции, доступной без входа.
pub struct PublicOutcome {
    pub response: ClientWireResponseProto,
    pub signed_in: Option<SignedIn>,
}

/// Чью сессию открыть.
pub struct SignedIn {
    pub username: String,
    /// Пароль, с которым вошли. `None`, если он только что задан.
    pub password: Option<CredentialsVersion>,
    /// Аккаунт создан этим же запросом: уведомлять о таком входе некого.
    pub is_registration: bool,
}

impl SignedIn {
    const fn with_new_password(username: String) -> Self {
        Self {
            username,
            password: None,
            is_registration: false,
        }
    }
}

impl PublicOutcome {
    fn reply(response: ClientWireResponseProto) -> Self {
        Self {
            response,
            signed_in: None,
        }
    }
}

pub fn error_response(msg: impl Into<String>) -> ClientWireResponseProto {
    ClientWireResponseProto {
        ok: false,
        error_message: msg.into(),
        ..ClientWireResponseProto::default()
    }
}

fn ok_response() -> ClientWireResponseProto {
    ClientWireResponseProto {
        ok: true,
        server_time_ms: GatewayState::now_ms(),
        ..ClientWireResponseProto::default()
    }
}

/// У кого-то из участников сменились ключи: приложение получит их и повторит запрос.
fn keys_outdated() -> ClientWireResponseProto {
    ClientWireResponseProto {
        keys_outdated: true,
        ..error_response("Ключи чата обновились, повторите отправку")
    }
}

/// Сведения о самом аккаунте вызывающего.
fn account_response(account: &Account) -> ClientWireResponseProto {
    ClientWireResponseProto {
        username: account.username.clone(),
        display_name: account.display_name(),
        public_keys: Some(account.keys().to_proto()),
        ..ok_response()
    }
}

fn check_space(state: &GatewayState, op: i32) -> Result<(), &'static str> {
    let grows = ClientWireOp::try_from_proto(op).is_some_and(needs_space);
    if grows && state.disk.is_low(state.storage.disk_traffic()) {
        note_failure();
        return Err(DISK_IS_FULL);
    }
    Ok(())
}

/// Операции до входа. `device`: cookie устройства, если она есть.
pub fn execute_public(
    state: &GatewayState,
    req: ClientWireRequestProto,
    device: Option<&str>,
) -> PublicOutcome {
    if let Err(refused) = check_space(state, req.op) {
        return PublicOutcome::reply(error_response(refused));
    }
    let result = match ClientWireOp::try_from_proto(req.op) {
        Some(ClientWireOp::StartLogin) => {
            login::start(state, &req, device).map(PublicOutcome::reply)
        }
        Some(ClientWireOp::FinishLogin) => login::finish(state, &req),
        Some(ClientWireOp::StartPasswordReset) => {
            login::start_reset(state, &req).map(PublicOutcome::reply)
        }
        Some(ClientWireOp::FinishPasswordReset) => login::finish_reset(state, req),
        Some(ClientWireOp::StartRegister) => register::start(state, &req).map(PublicOutcome::reply),
        Some(ClientWireOp::FinishRegister) => register::finish(state, req),
        Some(ClientWireOp::CheckUsername) => {
            register::check_username(state, &req).map(PublicOutcome::reply)
        }
        // Без проверки у провайдера вход по одной почте открывал бы любой аккаунт
        Some(ClientWireOp::SsoLogin) => {
            Err("Корпоративный вход (SSO) пока не настроен. Войдите по паролю".to_string())
        }
        _ => Err("Неизвестный код операции".to_string()),
    };
    result.unwrap_or_else(|e| PublicOutcome::reply(error_response(e)))
}

/// Операции вошедшего пользователя.
pub fn execute(
    state: &GatewayState,
    session: &SessionKey,
    req: &ClientWireRequestProto,
) -> ClientWireResponseProto {
    if let Err(refused) = check_space(state, req.op) {
        return error_response(refused);
    }
    let result = match ClientWireOp::try_from_proto(req.op) {
        Some(ClientWireOp::GetState) => directory::get_state(state, req),
        Some(ClientWireOp::SearchDirectory) => directory::search(state, req),
        Some(ClientWireOp::FetchChatKeys) => chat_keys::fetch(state, req),
        Some(ClientWireOp::PublishChatKey) => chat_keys::publish(state, req),
        Some(ClientWireOp::SendChatMessage) => send::send_message(state, req),
        Some(ClientWireOp::FetchChatHistory) => history::fetch(state, req),
        Some(ClientWireOp::MarkChatRead) => receipts::mark_read(state, req),
        Some(ClientWireOp::EditChatMessage) => message_changes::edit(state, req),
        Some(ClientWireOp::DeleteChatMessage) => message_changes::delete(state, req),
        Some(ClientWireOp::UploadMediaChunk) => media::upload_chunk(state, req),
        Some(ClientWireOp::FetchMediaChunks) => media::fetch_chunks(state, req),
        Some(ClientWireOp::DiscardMediaUpload) => media::discard_upload(state, req),
        Some(ClientWireOp::FetchPrivateData) => private_data::fetch(state, req),
        Some(ClientWireOp::StorePrivateData) => private_data::store(state, session, req),
        Some(ClientWireOp::FetchKeyLog) => key_log::fetch(state, req),
        Some(ClientWireOp::AuditKeyLog) => key_log::audit(state, req),
        Some(ClientWireOp::ListDevices) => devices::list(state, session),
        Some(ClientWireOp::EndDevice) => devices::end(state, session, req),
        Some(ClientWireOp::EndOtherDevices) => devices::end_others(state, session, req),
        Some(ClientWireOp::ChangeDisplayName) => profile::rename(state, req),
        Some(ClientWireOp::StartPasswordChange) => password_change::start(state, session, req),
        Some(ClientWireOp::FinishPasswordChange) => password_change::finish(state, session, req),
        Some(ClientWireOp::FetchLoginNotices) => login_notices::fetch(state, session, req),
        Some(ClientWireOp::ConfirmLogin) => login_notices::confirm(state, session, req),
        _ => Err("Неизвестный код операции".to_string()),
    };
    result.unwrap_or_else(error_response)
}

fn caller(state: &GatewayState, req: &ClientWireRequestProto) -> Result<Arc<Account>, String> {
    state
        .account(&req.caller_username)
        .ok_or_else(|| "Аккаунт не найден".to_string())
}

/// Выполняет работу в пуле блокирующих потоков.
pub async fn run_blocking<T: Send + 'static>(
    state: &Arc<GatewayState>,
    work: impl FnOnce(&GatewayState) -> T + Send + 'static,
) -> Result<T, String> {
    let state = Arc::clone(state);
    let request = tracing::Span::current();
    let waiting = tracing::info_span!("wait_for_thread");
    tokio::task::spawn_blocking(move || {
        drop(waiting);
        let _request = request.entered();
        let _step = tracing::info_span!("work").entered();
        work(&state)
    })
    .await
    .map_err(|e| {
        tracing::error!(error = %e, "операция аварийно завершилась");
        "Внутренняя ошибка сервера".to_string()
    })
}

//! Операции клиентского протокола `client-wire`.
//!
//! Имя вызывающего в запросе уже проверено в `client_wire_auth`. Операции синхронные
//! (диск и криптография), поэтому выполняются вне потоков обслуживания сети.

mod account;
mod chat;
mod directory;
mod history;
mod media;
mod message_changes;
pub mod password_policy;
mod payload;
mod receipts;
mod sealed;
mod search;
mod send;

pub use media::purge_stale_uploads;

use crate::state::GatewayState;
use cryptox_proto::{ClientWireOp, ClientWireRequestProto, ClientWireResponseProto};
use std::sync::Arc;

pub type OpResult = Result<ClientWireResponseProto, String>;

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
        ..ClientWireResponseProto::default()
    }
}

pub fn execute(state: &GatewayState, req: &ClientWireRequestProto) -> ClientWireResponseProto {
    let result = match ClientWireOp::try_from_proto(req.op) {
        Some(ClientWireOp::Login) => account::login(state, req),
        Some(ClientWireOp::Register) => account::register(state, req),
        // Без проверки у провайдера вход по одной почте открывал любой аккаунт
        Some(ClientWireOp::SsoLogin) => {
            Err("Корпоративный вход (SSO) пока не настроен. Войдите по паролю".to_string())
        }
        Some(ClientWireOp::RecoverPassword) => account::recover_password(state, req),
        Some(ClientWireOp::CheckUsername) => account::check_username(state, req),
        Some(ClientWireOp::CloudSyncNewDevice) => account::sync_new_device(state, req),
        Some(ClientWireOp::GetState) => directory::get_state(state, req),
        Some(ClientWireOp::SearchDirectory) => directory::search(state, req),
        Some(ClientWireOp::SendChatMessage) => send::send_message(state, req),
        Some(ClientWireOp::FetchChatHistory) => history::fetch(state, req),
        Some(ClientWireOp::SearchChatMessages) => search::search_messages(state, req),
        Some(ClientWireOp::MarkChatRead) => receipts::mark_read(state, req),
        Some(ClientWireOp::EditChatMessage) => message_changes::edit(state, req),
        Some(ClientWireOp::DeleteChatMessage) => message_changes::delete(state, req),
        Some(ClientWireOp::UploadVoiceChunk) => media::upload_chunk(state, req),
        Some(ClientWireOp::FetchVoiceChunks) => media::fetch_chunks(state, req),
        Some(ClientWireOp::DiscardVoiceUpload) => media::discard_upload(state, req),
        Some(ClientWireOp::PublishKeyPackages) => sealed::publish_key_packages(state, req),
        Some(ClientWireOp::ClaimKeyPackages) => sealed::claim_key_packages(state, req),
        Some(ClientWireOp::SendSealed) => sealed::send(state, req),
        Some(ClientWireOp::FetchSealed) => sealed::fetch(state, req),
        None | Some(ClientWireOp::Unspecified) => {
            Err("Неизвестный код операции Protobuf".to_string())
        }
    };
    result.unwrap_or_else(error_response)
}

/// Выполняет работу в пуле блокирующих потоков.
pub async fn run_blocking<T: Send + 'static>(
    state: &Arc<GatewayState>,
    work: impl FnOnce(&GatewayState) -> T + Send + 'static,
) -> Result<T, String> {
    let state = Arc::clone(state);
    tokio::task::spawn_blocking(move || work(&state))
        .await
        .map_err(|e| {
            tracing::error!(error = %e, "операция аварийно завершилась");
            "Внутренняя ошибка сервера".to_string()
        })
}

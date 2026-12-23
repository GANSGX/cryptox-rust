//! `GET /key-log/audit/{epoch}`: журнал ключей для независимых контролёров. Имен в нем нет.

use crate::{ops::run_blocking, rate_limit::ClientAddr, state::GatewayState};
use axum::{
    extract::{Path, State},
    http::{StatusCode, header},
    response::{IntoResponse, Response},
};
use prost::Message;
use std::sync::Arc;

const STEPS_PER_REPLY: u64 = 32;
const RETRY_AFTER_SECONDS: &str = "60";

pub async fn api_key_log_audit(
    State(state): State<Arc<GatewayState>>,
    addr: ClientAddr,
    Path(epoch): Path<u64>,
) -> Response {
    if !addr.may_read_log(&state) {
        return (
            StatusCode::TOO_MANY_REQUESTS,
            [(header::RETRY_AFTER, RETRY_AFTER_SECONDS)],
        )
            .into_response();
    }
    let audit = run_blocking(&state, move |state| {
        state.key_log.audit(epoch, STEPS_PER_REPLY)
    })
    .await;
    match audit {
        Ok(Ok(audit)) => (
            [
                (header::CONTENT_TYPE, "application/x-protobuf"),
                (header::CACHE_CONTROL, "no-store"),
            ],
            audit.encode_to_vec(),
        )
            .into_response(),
        Ok(Err(e)) => {
            tracing::error!(error = %e, "журнал ключей не прочитан для контролёра");
            StatusCode::SERVICE_UNAVAILABLE.into_response()
        }
        Err(_) => StatusCode::SERVICE_UNAVAILABLE.into_response(),
    }
}

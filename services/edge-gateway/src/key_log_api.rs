//! `GET /key-log/audit/{epoch}`: журнал ключей для независимых контролёров. Имен в нем нет.

use crate::{limits::ClientAddr, ops::run_blocking, state::GatewayState};
use axum::{
    extract::{Path, State},
    http::{StatusCode, header},
    response::{IntoResponse, Response},
};
use prost::Message;
use std::{sync::Arc, time::Duration};
use tokio::time::timeout;

const STEPS_PER_REPLY: u64 = 32;
const RETRY_AFTER_SECONDS: &str = "10";
const MAX_QUEUE_TIME: Duration = Duration::from_secs(10);

pub async fn api_key_log_audit(
    State(state): State<Arc<GatewayState>>,
    addr: ClientAddr,
    Path(epoch): Path<u64>,
) -> Response {
    let busy = || {
        let retry = [(header::RETRY_AFTER, RETRY_AFTER_SECONDS)];
        (StatusCode::TOO_MANY_REQUESTS, retry).into_response()
    };
    if !addr.may_audit_log(&state) {
        return busy();
    }
    let Ok(Ok(_slot)) = timeout(MAX_QUEUE_TIME, state.log_audits.acquire()).await else {
        return busy();
    };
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

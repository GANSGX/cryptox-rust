//! Двоичный RPC между узлами по HTTP. Доступ дает только подписанный токен сервиса.

use crate::{
    cluster_mesh::{InternalRpcCommand, InternalRpcResponse, execute_command},
    state::GatewayState,
};
use axum::{body::Bytes, extract::State, http::header, response::IntoResponse};
use std::sync::Arc;

/// `POST /rpc/v1/protobuf`.
pub async fn api_protobuf_rpc(
    State(state): State<Arc<GatewayState>>,
    body: Bytes,
) -> impl IntoResponse {
    let resp = match InternalRpcCommand::from_protobuf_wire(&body) {
        Ok(cmd) => execute_command(&state.gateway, cmd, GatewayState::now_ms()),
        Err(_) => InternalRpcResponse::ServiceErr("invalid binary protobuf RPC frame".into()),
    };
    (
        [(header::CONTENT_TYPE, "application/x-protobuf")],
        resp.to_protobuf_wire(),
    )
}

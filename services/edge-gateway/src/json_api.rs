//! JSON-маршруты чатов: тонкая обертка над операциями `client-wire`.

use crate::{
    client_wire_auth::run_session_op,
    session_auth::{AuthSession, foreign_account_response},
    state::GatewayState,
};
use axum::{
    Json,
    extract::{Query, State},
    http::StatusCode,
};
use cryptox_proto::{ClientWireOp, ClientWireRequestProto, ClientWireResponseProto};
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::{Arc, atomic::Ordering};

type JsonReply = (StatusCode, Json<Value>);

async fn run(
    state: &Arc<GatewayState>,
    session: AuthSession,
    claimed: &str,
    req: ClientWireRequestProto,
    render: impl FnOnce(ClientWireResponseProto) -> Value,
) -> JsonReply {
    if !session.owns(state, claimed) {
        return foreign_account_response();
    }
    let resp = run_session_op(state, session, req).await;
    if resp.ok {
        (StatusCode::OK, Json(render(resp)))
    } else {
        (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": resp.error_message })),
        )
    }
}

fn request(op: ClientWireOp) -> ClientWireRequestProto {
    ClientWireRequestProto {
        op: op as i32,
        ..ClientWireRequestProto::default()
    }
}

pub async fn api_get_state(
    session: AuthSession,
    State(state): State<Arc<GatewayState>>,
) -> Json<Value> {
    let local_users: Vec<Value> = state
        .enclave(&session.username)
        .iter()
        .map(|me| {
            json!({
                "username": me.username,
                "display_name": me.display_name,
                "device_number": me.device_number,
                "vault_version": me.vault_version.load(Ordering::Relaxed),
            })
        })
        .collect();
    let disk = state.disk_storage.as_ref().map(|s| s.metrics());
    Json(json!({
        "local_users": local_users,
        "services": {
            "auth_down": state.auth_down.load(Ordering::Relaxed),
            "directory_down": state.directory_down.load(Ordering::Relaxed),
            "presence_down": state.presence_down.load(Ordering::Relaxed),
            "absorbed_sidecar_failures": state.gateway.absorbed_sidecar_failures(),
            "storage_l1_hits": disk.map_or(0, |m| m.l1_cache_hits),
            "storage_l2_reads": disk.map_or(0, |m| m.l2_disk_reads),
            "storage_disk_commits": disk.map_or(0, |m| m.disk_group_commits),
            "storage_records_written": disk.map_or(0, |m| m.disk_records_written),
        },
    }))
}

#[derive(Deserialize)]
pub struct CloudSyncReqDto {
    pub username: String,
}

pub async fn api_cloud_sync_new_device(
    session: AuthSession,
    State(state): State<Arc<GatewayState>>,
    Json(req): Json<CloudSyncReqDto>,
) -> JsonReply {
    let wire = request(ClientWireOp::CloudSyncNewDevice);
    run(&state, session, &req.username, wire, |resp| {
        json!({
            "device_number": resp.device_number,
            "vault_version": resp.vault_version,
        })
    })
    .await
}

#[derive(Deserialize)]
pub struct SearchQueryDto {
    pub caller: String,
    #[serde(default)]
    pub q: String,
}

pub async fn api_search_users(
    session: AuthSession,
    State(state): State<Arc<GatewayState>>,
    Query(query): Query<SearchQueryDto>,
) -> JsonReply {
    let wire = ClientWireRequestProto {
        search_query: query.q,
        ..request(ClientWireOp::SearchDirectory)
    };
    run(&state, session, &query.caller, wire, |resp| {
        let entries: Vec<Value> = resp
            .peers
            .iter()
            .map(|p| json!({ "username": p.username, "display_name": p.display_name }))
            .collect();
        json!({ "entries": entries })
    })
    .await
}

#[derive(Deserialize)]
pub struct SendMessageReqDto {
    pub sender_username: String,
    pub recipient_username: String,
    pub plaintext: String,
}

pub async fn api_send_message(
    session: AuthSession,
    State(state): State<Arc<GatewayState>>,
    Json(req): Json<SendMessageReqDto>,
) -> JsonReply {
    let wire = ClientWireRequestProto {
        peer_username: req.recipient_username,
        plaintext_message: req.plaintext,
        ..request(ClientWireOp::SendChatMessage)
    };
    run(
        &state,
        session,
        &req.sender_username,
        wire,
        |_| json!({ "status": "sent" }),
    )
    .await
}

#[derive(Deserialize)]
pub struct MarkReadReqDto {
    pub reader_username: String,
    pub peer_username: String,
}

pub async fn api_mark_chat_read(
    session: AuthSession,
    State(state): State<Arc<GatewayState>>,
    Json(req): Json<MarkReadReqDto>,
) -> JsonReply {
    let wire = ClientWireRequestProto {
        peer_username: req.peer_username,
        ..request(ClientWireOp::MarkChatRead)
    };
    run(
        &state,
        session,
        &req.reader_username,
        wire,
        |_| json!({ "status": "ok" }),
    )
    .await
}

#[derive(Deserialize)]
pub struct HistoryQueryDto {
    pub caller: String,
    pub peer: String,
    #[serde(default)]
    pub before: String,
}

pub async fn api_chat_history(
    session: AuthSession,
    State(state): State<Arc<GatewayState>>,
    Query(query): Query<HistoryQueryDto>,
) -> JsonReply {
    let wire = ClientWireRequestProto {
        peer_username: query.peer,
        before_message_id_short: query.before,
        ..request(ClientWireOp::FetchChatHistory)
    };
    run(&state, session, &query.caller, wire, |resp| {
        let messages: Vec<Value> = resp
            .messages
            .iter()
            .map(|m| {
                json!({
                    "sender_username": m.sender_username,
                    "ratchet_step": m.ratchet_step,
                    "message_id_short": m.message_id_short,
                    "timestamp_ms": m.timestamp_ms,
                    "is_read_by_peer": m.is_read_by_peer,
                    "decrypted_text": m.decrypted_text,
                    "wire_bytes_len": m.wire_bytes_len,
                })
            })
            .collect();
        json!({
            "channel_id": resp.channel_id_hex,
            "messages": messages,
            "has_more": resp.has_more,
            "next_before": resp.next_before_message_id_short,
        })
    })
    .await
}

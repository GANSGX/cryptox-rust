//! Команды внутреннего RPC и их выполнение.

use super::RpcMeshError;
use crate::EdgeGateway;
use cryptox_proto::{
    ChannelId, EncryptedEnvelope, InternalRpcRequestProto, InternalRpcResponseProto, MessageId,
    RpcMethodId, SignedSessionToken,
};
use prost::Message;
use serde::{Deserialize, Serialize};

/// Внутренние RPC-команды между `edge-gateway` и микросервисами (сериализуются строго в бинарный Protobuf `InternalRpcRequestProto`).
#[derive(Clone, Serialize, Deserialize)]
pub enum InternalRpcCommand {
    /// Запрос к `messaging-svc`: маршрутизация и сохранение `EncryptedEnvelope`.
    RouteMessage {
        token_wire: Vec<u8>,
        envelope_wire: Vec<u8>,
        now_ms: u64,
    },
    /// Запрос к `messaging-svc`: курсорная выгрузка истории `UUIDv7`.
    FetchHistory {
        token_wire: Vec<u8>,
        channel_id_bytes: [u8; 16],
        before_cursor_bytes: Option<[u8; 16]>,
        limit: usize,
        now_ms: u64,
    },
    /// Запрос к `user-directory-svc`: поиск сотрудников по `@username`.
    SearchDirectory {
        token_wire: Vec<u8>,
        prefix: String,
        limit: usize,
        now_ms: u64,
    },
    /// Запрос к `presence-receipts-svc`: обновление онлайн-статуса и водораздела прочтения.
    PresenceAndReadReceipt {
        token_wire: Vec<u8>,
        channel_id_bytes: [u8; 16],
        message_id_bytes: [u8; 16],
        now_ms: u64,
    },
    /// Проверка живости узла (`Health Probe` для `HalfOpen` предохранителя).
    PingHealth,
}

impl InternalRpcCommand {
    #[must_use]
    pub fn to_protobuf_wire(&self) -> Vec<u8> {
        let proto = match self {
            Self::PingHealth => InternalRpcRequestProto {
                method: RpcMethodId::PingHealth as i32,
                token_wire: Vec::new(),
                envelope_wire: Vec::new(),
                channel_id: Vec::new(),
                message_id_or_cursor: Vec::new(),
                search_prefix: String::new(),
                limit: 0,
                now_ms: 0,
            },
            Self::RouteMessage {
                token_wire,
                envelope_wire,
                now_ms,
            } => InternalRpcRequestProto {
                method: RpcMethodId::RouteMessage as i32,
                token_wire: token_wire.clone(),
                envelope_wire: envelope_wire.clone(),
                channel_id: Vec::new(),
                message_id_or_cursor: Vec::new(),
                search_prefix: String::new(),
                limit: 0,
                now_ms: *now_ms,
            },
            Self::FetchHistory {
                token_wire,
                channel_id_bytes,
                before_cursor_bytes,
                limit,
                now_ms,
            } => InternalRpcRequestProto {
                method: RpcMethodId::FetchHistory as i32,
                token_wire: token_wire.clone(),
                envelope_wire: Vec::new(),
                channel_id: channel_id_bytes.to_vec(),
                message_id_or_cursor: before_cursor_bytes.map(|c| c.to_vec()).unwrap_or_default(),
                search_prefix: String::new(),
                limit: *limit as u32,
                now_ms: *now_ms,
            },
            Self::SearchDirectory {
                token_wire,
                prefix,
                limit,
                now_ms,
            } => InternalRpcRequestProto {
                method: RpcMethodId::SearchDirectory as i32,
                token_wire: token_wire.clone(),
                envelope_wire: Vec::new(),
                channel_id: Vec::new(),
                message_id_or_cursor: Vec::new(),
                search_prefix: prefix.clone(),
                limit: *limit as u32,
                now_ms: *now_ms,
            },
            Self::PresenceAndReadReceipt {
                token_wire,
                channel_id_bytes,
                message_id_bytes,
                now_ms,
            } => InternalRpcRequestProto {
                method: RpcMethodId::PresenceAndReadReceipt as i32,
                token_wire: token_wire.clone(),
                envelope_wire: Vec::new(),
                channel_id: channel_id_bytes.to_vec(),
                message_id_or_cursor: message_id_bytes.to_vec(),
                search_prefix: String::new(),
                limit: 0,
                now_ms: *now_ms,
            },
        };
        proto.encode_to_vec()
    }

    pub fn from_protobuf_wire(bytes: &[u8]) -> Result<Self, RpcMeshError> {
        let proto = InternalRpcRequestProto::decode(bytes)
            .map_err(|_| RpcMeshError::ZeroTrustAuthFailed)?;
        match RpcMethodId::try_from_proto(proto.method) {
            Some(RpcMethodId::PingHealth) => Ok(Self::PingHealth),
            Some(RpcMethodId::RouteMessage) => Ok(Self::RouteMessage {
                token_wire: proto.token_wire,
                envelope_wire: proto.envelope_wire,
                now_ms: proto.now_ms,
            }),
            Some(RpcMethodId::FetchHistory) => {
                let channel_id_bytes: [u8; 16] = proto
                    .channel_id
                    .as_slice()
                    .try_into()
                    .map_err(|_| RpcMeshError::ZeroTrustAuthFailed)?;
                let before_cursor_bytes = if proto.message_id_or_cursor.is_empty() {
                    None
                } else {
                    Some(
                        proto
                            .message_id_or_cursor
                            .as_slice()
                            .try_into()
                            .map_err(|_| RpcMeshError::ZeroTrustAuthFailed)?,
                    )
                };
                Ok(Self::FetchHistory {
                    token_wire: proto.token_wire,
                    channel_id_bytes,
                    before_cursor_bytes,
                    limit: proto.limit as usize,
                    now_ms: proto.now_ms,
                })
            }
            Some(RpcMethodId::SearchDirectory) => Ok(Self::SearchDirectory {
                token_wire: proto.token_wire,
                prefix: proto.search_prefix,
                limit: proto.limit as usize,
                now_ms: proto.now_ms,
            }),
            Some(RpcMethodId::PresenceAndReadReceipt) => {
                let channel_id_bytes: [u8; 16] = proto
                    .channel_id
                    .as_slice()
                    .try_into()
                    .map_err(|_| RpcMeshError::ZeroTrustAuthFailed)?;
                let message_id_bytes: [u8; 16] = proto
                    .message_id_or_cursor
                    .as_slice()
                    .try_into()
                    .map_err(|_| RpcMeshError::ZeroTrustAuthFailed)?;
                Ok(Self::PresenceAndReadReceipt {
                    token_wire: proto.token_wire,
                    channel_id_bytes,
                    message_id_bytes,
                    now_ms: proto.now_ms,
                })
            }
            _ => Err(RpcMeshError::ZeroTrustAuthFailed),
        }
    }
}

/// Ответ микросервиса по внутреннему Zero-Trust RPC (сериализуется строго в бинарный Protobuf `InternalRpcResponseProto`).
#[derive(Clone, Serialize, Deserialize)]
pub enum InternalRpcResponse {
    OkBytes(Vec<u8>),
    Pong,
    ServiceErr(String),
}

impl InternalRpcResponse {
    #[must_use]
    pub fn to_protobuf_wire(&self) -> Vec<u8> {
        let proto = match self {
            Self::OkBytes(b) => InternalRpcResponseProto {
                ok: true,
                payload_wire: b.clone(),
                error_message: String::new(),
            },
            Self::Pong => InternalRpcResponseProto {
                ok: true,
                payload_wire: Vec::new(),
                error_message: String::new(),
            },
            Self::ServiceErr(err) => InternalRpcResponseProto {
                ok: false,
                payload_wire: Vec::new(),
                error_message: err.clone(),
            },
        };
        proto.encode_to_vec()
    }

    pub fn from_protobuf_wire(bytes: &[u8]) -> Result<Self, RpcMeshError> {
        let proto = InternalRpcResponseProto::decode(bytes).map_err(|e| {
            RpcMeshError::NetworkTransportError {
                service: "protobuf-decode",
                reason: e.to_string(),
            }
        })?;
        if !proto.ok {
            return Ok(Self::ServiceErr(proto.error_message));
        }
        if proto.payload_wire.is_empty() {
            Ok(Self::Pong)
        } else {
            Ok(Self::OkBytes(proto.payload_wire))
        }
    }
}

/// Выполняет команду. Время передает принимающий узел: поле `now_ms` из кадра не используется,
/// иначе прошлым временем можно было бы оживить истекший токен.
pub(crate) fn execute_command(
    gw: &EdgeGateway,
    cmd: InternalRpcCommand,
    now_ms: u64,
) -> InternalRpcResponse {
    match cmd {
        InternalRpcCommand::PingHealth => InternalRpcResponse::Pong,
        InternalRpcCommand::RouteMessage {
            token_wire,
            envelope_wire,
            now_ms: _,
        } => {
            let Ok(token) = SignedSessionToken::from_wire_bytes(&token_wire) else {
                return InternalRpcResponse::ServiceErr("invalid token wire".into());
            };
            let Ok(envelope) = EncryptedEnvelope::from_wire_bytes(&envelope_wire) else {
                return InternalRpcResponse::ServiceErr("invalid envelope wire".into());
            };
            match gw
                .messaging_service()
                .route_and_persist_envelope(&token, envelope, now_ms)
            {
                Ok(ack) => InternalRpcResponse::OkBytes(ack.encode_to_vec()),
                Err(e) => InternalRpcResponse::ServiceErr(e.to_string()),
            }
        }
        InternalRpcCommand::FetchHistory {
            token_wire,
            channel_id_bytes,
            before_cursor_bytes,
            limit,
            now_ms: _,
        } => {
            let Ok(token) = SignedSessionToken::from_wire_bytes(&token_wire) else {
                return InternalRpcResponse::ServiceErr("invalid token wire".into());
            };
            let Ok(channel_id) = ChannelId::from_slice(&channel_id_bytes) else {
                return InternalRpcResponse::ServiceErr("invalid channel_id".into());
            };
            let cursor = before_cursor_bytes
                .as_ref()
                .and_then(|b| MessageId::from_slice(b).ok());
            match gw
                .messaging_service()
                .fetch_channel_history(&token, channel_id, cursor, limit, now_ms)
            {
                Ok(page) => InternalRpcResponse::OkBytes(page.encode_to_vec()),
                Err(e) => InternalRpcResponse::ServiceErr(e.to_string()),
            }
        }
        InternalRpcCommand::SearchDirectory {
            token_wire,
            prefix,
            limit,
            now_ms: _,
        } => {
            let Ok(token) = SignedSessionToken::from_wire_bytes(&token_wire) else {
                return InternalRpcResponse::ServiceErr("invalid token wire".into());
            };
            match gw
                .directory_service()
                .search_by_prefix(&token, &prefix, limit, now_ms)
            {
                Ok(res) => InternalRpcResponse::OkBytes(res.encode_to_vec()),
                Err(e) => InternalRpcResponse::ServiceErr(e.to_string()),
            }
        }
        InternalRpcCommand::PresenceAndReadReceipt {
            token_wire,
            channel_id_bytes,
            message_id_bytes,
            now_ms: _,
        } => {
            let Ok(token) = SignedSessionToken::from_wire_bytes(&token_wire) else {
                return InternalRpcResponse::ServiceErr("invalid token wire".into());
            };
            let Ok(channel_id) = ChannelId::from_slice(&channel_id_bytes) else {
                return InternalRpcResponse::ServiceErr("invalid channel_id".into());
            };
            let Ok(message_id) = MessageId::from_slice(&message_id_bytes) else {
                return InternalRpcResponse::ServiceErr("invalid message_id".into());
            };
            if let Err(e) = gw.presence_service().heartbeat_online(&token, now_ms) {
                return InternalRpcResponse::ServiceErr(e.to_string());
            }
            match gw
                .presence_service()
                .record_read_receipt(&token, channel_id, message_id, now_ms)
            {
                Ok(wm) => InternalRpcResponse::OkBytes(wm.last_read_message_id.to_vec()),
                Err(e) => InternalRpcResponse::ServiceErr(e.to_string()),
            }
        }
    }
}

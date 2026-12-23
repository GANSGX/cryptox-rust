//! Кадры с префиксом длины поверх TCP.

use super::{MAX_RPC_FRAME_BYTES, RpcMeshError};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
};

pub async fn write_length_prefixed_frame(
    stream: &mut TcpStream,
    frame_bytes: &[u8],
) -> Result<(), RpcMeshError> {
    if frame_bytes.len() > MAX_RPC_FRAME_BYTES {
        return Err(RpcMeshError::FrameTooLarge {
            size: frame_bytes.len(),
            max: MAX_RPC_FRAME_BYTES,
        });
    }
    let len_be = (frame_bytes.len() as u32).to_be_bytes();
    stream
        .write_all(&len_be)
        .await
        .map_err(|e| RpcMeshError::NetworkTransportError {
            service: "tcp-write",
            reason: e.to_string(),
        })?;
    stream
        .write_all(frame_bytes)
        .await
        .map_err(|e| RpcMeshError::NetworkTransportError {
            service: "tcp-write",
            reason: e.to_string(),
        })?;
    stream
        .flush()
        .await
        .map_err(|e| RpcMeshError::NetworkTransportError {
            service: "tcp-flush",
            reason: e.to_string(),
        })
}

pub async fn read_length_prefixed_frame(
    stream: &mut TcpStream,
    service: &'static str,
) -> Result<Vec<u8>, RpcMeshError> {
    let mut len_buf = [0u8; 4];
    stream
        .read_exact(&mut len_buf)
        .await
        .map_err(|e| RpcMeshError::NetworkTransportError {
            service,
            reason: e.to_string(),
        })?;
    let frame_len = u32::from_be_bytes(len_buf) as usize;
    if frame_len > MAX_RPC_FRAME_BYTES {
        return Err(RpcMeshError::FrameTooLarge {
            size: frame_len,
            max: MAX_RPC_FRAME_BYTES,
        });
    }
    let mut payload = vec![0u8; frame_len];
    stream
        .read_exact(&mut payload)
        .await
        .map_err(|e| RpcMeshError::NetworkTransportError {
            service,
            reason: e.to_string(),
        })?;
    Ok(payload)
}

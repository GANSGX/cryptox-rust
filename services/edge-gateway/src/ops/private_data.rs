//! Личные данные аккаунта, зашифрованные на устройстве владельца.

use super::{OpResult, caller, ok_response};
use crate::state::{GatewayState, read_failed, save_failed};
use cryptox_proto::{ClientWireRequestProto, ClientWireResponseProto, NONCE_LEN};

const MAX_PRIVATE_DATA_BYTES: usize = 192 * 1024;

pub fn fetch(state: &GatewayState, req: &ClientWireRequestProto) -> OpResult {
    let me = caller(state, req)?;
    let private_data = state
        .storage
        .get_private_data(state.tenant_id, me.user_id)
        .map_err(|e| read_failed(&e))?;
    Ok(ClientWireResponseProto {
        private_data,
        ..ok_response()
    })
}

/// Сохраняет следующую версию. Возвращает то, что теперь лежит на сервере: если другое
/// устройство успело раньше, приложение объединит изменения и повторит.
pub fn store(state: &GatewayState, req: &ClientWireRequestProto) -> OpResult {
    let me = caller(state, req)?;
    let blob = req
        .private_data
        .as_ref()
        .filter(|blob| {
            blob.tenant_id == state.tenant_id.as_bytes()
                && blob.user_id == me.user_id.as_bytes()
                && blob.nonce.len() == NONCE_LEN
                && blob.encrypted_payload.len() <= MAX_PRIVATE_DATA_BYTES
        })
        .ok_or("Некорректные личные данные")?;
    let saved = state
        .storage
        .store_private_data(blob)
        .map_err(|e| save_failed(&e))?;
    Ok(ClientWireResponseProto {
        private_data: Some(saved),
        ..ok_response()
    })
}

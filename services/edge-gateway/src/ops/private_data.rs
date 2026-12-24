//! Личные данные аккаунта, зашифрованные на устройстве владельца.

use super::{OpResult, caller, ok_response};
use crate::state::{GatewayState, read_failed, save_failed};
use cryptox_proto::{
    ClientWireRequestProto, ClientWireResponseProto, EncryptedVaultBlob, NONCE_LEN,
};

const MAX_PRIVATE_DATA_BYTES: usize = 192 * 1024;

/// Данные принадлежат этому человеку и не слишком велики. Открыть их сервер не может.
pub fn is_acceptable(blob: &EncryptedVaultBlob, tenant_id: &[u8], user_id: &[u8]) -> bool {
    blob.tenant_id == tenant_id
        && blob.user_id == user_id
        && blob.nonce.len() == NONCE_LEN
        && (1..=MAX_PRIVATE_DATA_BYTES).contains(&blob.encrypted_payload.len())
}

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
        .filter(|blob| is_acceptable(blob, state.tenant_id.as_bytes(), me.user_id.as_bytes()))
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

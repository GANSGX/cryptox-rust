//! Личные данные аккаунта, зашифрованные на устройстве владельца.

use super::{OpResult, caller, ok_response};
use crate::{
    session_auth::SESSION_REQUIRED_MESSAGE,
    session_registry::SessionKey,
    state::{GatewayState, read_failed, save_failed},
};
use cryptox_e2ee::first_private_version;
use cryptox_proto::{
    ClientWireRequestProto, ClientWireResponseProto, EncryptedVaultBlob, NONCE_LEN, PublicKeyBundle,
};

const MAX_PRIVATE_DATA_BYTES: usize = 192 * 1024;

/// Данные принадлежат этому человеку и не слишком велики. Открыть их сервер не может.
pub fn is_acceptable(blob: &EncryptedVaultBlob, tenant_id: &[u8], user_id: &[u8]) -> bool {
    blob.tenant_id == tenant_id
        && blob.user_id == user_id
        && blob.nonce.len() == NONCE_LEN
        && (1..=MAX_PRIVATE_DATA_BYTES).contains(&blob.encrypted_payload.len())
}

/// Годятся ли данные, с которых аккаунт начинает жить с этими ключами.
pub fn is_first(blob: &EncryptedVaultBlob, keys: &PublicKeyBundle) -> bool {
    is_acceptable(blob, &keys.tenant_id, &keys.user_id)
        && blob.vault_version == first_private_version(keys.key_version)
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
///
/// Сброс пароля меняет ключи и завершает сессии под тем же замком. Поэтому запрос вора, начатый
/// до сброса, либо сотрет сам сброс, либо остановит проверка сессии.
pub fn store(state: &GatewayState, session: &SessionKey, req: &ClientWireRequestProto) -> OpResult {
    let me = caller(state, req)?;
    let blob = req
        .private_data
        .as_ref()
        .filter(|blob| is_acceptable(blob, state.tenant_id.as_bytes(), me.user_id.as_bytes()))
        .ok_or("Некорректные личные данные")?;
    let saved = me.read(|_| {
        if state
            .sessions
            .resolve(session, GatewayState::now_ms())
            .is_none()
        {
            return Err(SESSION_REQUIRED_MESSAGE.to_string());
        }
        state
            .storage
            .store_private_data(blob)
            .map_err(|e| save_failed(&e))
    })?;
    if saved == *blob {
        // Другие устройства сразу увидят, что изменилось. Свою версию приложение узнает и пропустит
        let version = u32::try_from(saved.vault_version).unwrap_or(u32::MAX);
        let name = me.username.as_str();
        state
            .events
            .publish_to(&[name], "private_data_changed", name, name, version);
    }
    Ok(ClientWireResponseProto {
        private_data: Some(saved),
        ..ok_response()
    })
}

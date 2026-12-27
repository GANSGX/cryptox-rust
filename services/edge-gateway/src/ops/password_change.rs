//! Смена пароля в настройках. Старый пароль надо знать: открытую вкладку мог занять и чужой.

use super::{
    OpResult, caller, devices,
    login::{auth_fields, login_error},
    ok_response,
};
use crate::{
    session_registry::SessionKey,
    state::{GatewayState, NewPassword},
};
use auth_vault_svc::{AuthVaultError, DeviceNonce, LoginAttempt};
use cryptox_proto::{
    AuthResponseProto, ClientWireRequestProto, ClientWireResponseProto, CredentialKind,
};

const WRONG_OLD_PASSWORD: &str = "Старый пароль неверный";
const KIND: CredentialKind = CredentialKind::Password;

fn old_password_error(e: AuthVaultError) -> String {
    match e {
        AuthVaultError::InvalidCredentials => WRONG_OLD_PASSWORD.to_string(),
        other => login_error(KIND, other),
    }
}

/// Попытки считаются для каждой сессии отдельно: подбирая пароль на чужой вкладке, нельзя
/// закрыть вход хозяину на других устройствах.
fn attempt_mark(session: &SessionKey) -> DeviceNonce {
    let mut mark = DeviceNonce::default();
    blake3::Hasher::new_derive_key("cryptox 2026 password change attempts v1")
        .update(session)
        .finalize_xof()
        .fill(&mut mark);
    mark
}

pub fn start(state: &GatewayState, session: &SessionKey, req: &ClientWireRequestProto) -> OpResult {
    let auth = auth_fields(req)?;
    let me = caller(state, req)?;
    devices::check_settled(state, session)?;
    let service = state.gateway.auth_service();
    let opaque_new_password = service
        .start_enrollment(&me.username, KIND, &auth.opaque_new_password)
        .map_err(|e| login_error(KIND, e))?;
    let started = service
        .start_login(
            &LoginAttempt {
                tenant_id: state.tenant_id,
                username: &me.username,
                kind: KIND,
                message: &auth.opaque_message,
                device: Some(attempt_mark(session)),
            },
            GatewayState::now_ms(),
        )
        .map_err(old_password_error)?;
    Ok(ClientWireResponseProto {
        auth: Some(AuthResponseProto {
            login_id: started.login_id.to_vec(),
            opaque_message: started.message,
            opaque_new_password,
            ..AuthResponseProto::default()
        }),
        ..ok_response()
    })
}

pub fn finish(
    state: &GatewayState,
    session: &SessionKey,
    req: &ClientWireRequestProto,
) -> OpResult {
    let auth = auth_fields(req)?;
    let me = caller(state, req)?;
    let vault = auth
        .password_vault
        .clone()
        .ok_or("Некорректный запрос смены пароля")?;
    devices::check_settled(state, session)?;
    let proven = state
        .gateway
        .auth_service()
        .finish_login(&auth.login_id, &auth.opaque_message, GatewayState::now_ms())
        .map_err(old_password_error)?;
    if proven.username != me.username || proven.kind != KIND {
        return Err(WRONG_OLD_PASSWORD.to_string());
    }
    let password = NewPassword {
        record: auth.opaque_new_password.clone(),
        vault,
    };
    state.replace_password(&me, session, password)?;
    devices::announce(state, &me.username);
    Ok(ok_response())
}

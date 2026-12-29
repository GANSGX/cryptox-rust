//! Вход и сброс пароля по ключу восстановления.
//!
//! Пароль и ключ восстановления остаются на устройстве. После входа по ключу восстановления
//! сервер выдает не сессию, а разрешение задать новый пароль.

use super::{OpResult, PublicOutcome, SignedIn, account_response, ok_response, private_data};
use crate::state::{AccountRecovery, GatewayState, NewPassword, ResetTicket};
use auth_vault_svc::{AuthVaultError, LoginAttempt};
use cryptox_proto::{
    AuthRequestProto, AuthResponseProto, ClientWireRequestProto, ClientWireResponseProto,
    CredentialKind, PreviousMastersProto,
};
use rand_core::{OsRng, RngCore};

/// Одинаковый ответ для неизвестного логина и неверного пароля, чтобы по нему нельзя было
/// искать аккаунты.
const BAD_PASSWORD: &str = "Неверный логин или пароль";
const BAD_RECOVERY_KEY: &str = "Неверный логин или ключ восстановления";
const MAX_LOGIN_BYTES: usize = 254;
const RESET_TICKET_TTL_MS: u64 = 10 * 60 * 1000;

pub(super) fn auth_fields(req: &ClientWireRequestProto) -> Result<&AuthRequestProto, String> {
    req.auth
        .as_ref()
        .ok_or_else(|| "Некорректный запрос входа".to_string())
}

const fn bad_credentials(kind: CredentialKind) -> &'static str {
    match kind {
        CredentialKind::Password => BAD_PASSWORD,
        CredentialKind::RecoveryKey => BAD_RECOVERY_KEY,
    }
}

pub(super) fn login_error(kind: CredentialKind, e: AuthVaultError) -> String {
    match e {
        AuthVaultError::InvalidCredentials | AuthVaultError::UserNotFound => {
            bad_credentials(kind).to_string()
        }
        AuthVaultError::AccountTemporarilyLocked { locked_until_ms } => {
            let minutes = locked_until_ms
                .saturating_sub(GatewayState::now_ms())
                .div_ceil(60_000);
            format!("Слишком много неудачных попыток. Попробуйте через {minutes} мин")
        }
        AuthVaultError::LoginNotFound => "Вход занял слишком много времени, повторите".to_string(),
        other => {
            if other.is_server_fault() {
                crate::telemetry::note_failure();
            }
            tracing::warn!(error = %other, "вход не выполнен");
            "Вход временно недоступен, попробуйте позже".to_string()
        }
    }
}

pub fn start(state: &GatewayState, req: &ClientWireRequestProto, device: Option<&str>) -> OpResult {
    let auth = auth_fields(req)?;
    let kind = auth.credential();
    if req.caller_username.len() > MAX_LOGIN_BYTES {
        return Err(bad_credentials(kind).to_string());
    }
    let username = state.resolve_identifier(&req.caller_username);
    let started = state
        .gateway
        .auth_service()
        .start_login(
            &LoginAttempt {
                tenant_id: state.tenant_id,
                username: &username,
                kind,
                message: &auth.opaque_message,
                device: device.and_then(|raw| state.device_marks.verify(&username, raw)),
            },
            GatewayState::now_ms(),
        )
        .map_err(|e| login_error(kind, e))?;
    Ok(ClientWireResponseProto {
        auth: Some(AuthResponseProto {
            login_id: started.login_id.to_vec(),
            opaque_message: started.message,
            ..AuthResponseProto::default()
        }),
        ..ok_response()
    })
}

pub fn finish(state: &GatewayState, req: &ClientWireRequestProto) -> Result<PublicOutcome, String> {
    let auth = auth_fields(req)?;
    let now_ms = GatewayState::now_ms();
    let done = state
        .gateway
        .auth_service()
        .finish_login(&auth.login_id, &auth.opaque_message, now_ms)
        .map_err(|e| login_error(auth.credential(), e))?;
    let account = state
        .account(&done.username)
        .ok_or(bad_credentials(done.kind))?;
    if let Err(e) = state.publish_to_directory(&account) {
        tracing::warn!(error = %e, "аккаунт не добавлен в поиск");
    }

    let (vault, login_id, signed_in) = match done.kind {
        CredentialKind::Password => (
            account.read(|record| record.password_vault.clone()),
            Vec::new(),
            Some(SignedIn {
                username: done.username,
                password: Some(done.version),
                is_registration: false,
            }),
        ),
        CredentialKind::RecoveryKey => (
            account.read(|record| record.recovery_vault.clone()),
            issue_ticket(state, done.username, now_ms),
            None,
        ),
    };
    Ok(PublicOutcome {
        response: ClientWireResponseProto {
            auth: Some(AuthResponseProto {
                login_id,
                vault,
                previous_masters: Some(PreviousMastersProto {
                    vaults: account.read(|record| record.previous_masters.clone()),
                }),
                ..AuthResponseProto::default()
            }),
            ..account_response(&account)
        },
        signed_in,
    })
}

fn issue_ticket(state: &GatewayState, username: String, now_ms: u64) -> Vec<u8> {
    let mut id = [0u8; 32];
    OsRng.fill_bytes(&mut id);
    state.reset_tickets.insert(
        id,
        ResetTicket {
            username,
            expires_at_ms: now_ms.saturating_add(RESET_TICKET_TTL_MS),
        },
    );
    id.to_vec()
}

fn ticket_id(auth: &AuthRequestProto) -> Result<[u8; 32], String> {
    auth.login_id
        .as_slice()
        .try_into()
        .map_err(|_| expired_ticket())
}

fn expired_ticket() -> String {
    "Время на смену пароля истекло, введите ключ восстановления еще раз".to_string()
}

pub fn start_reset(state: &GatewayState, req: &ClientWireRequestProto) -> OpResult {
    let auth = auth_fields(req)?;
    let username = state
        .reset_tickets
        .get(&ticket_id(auth)?)
        .filter(|ticket| GatewayState::now_ms() < ticket.expires_at_ms)
        .map(|ticket| ticket.username.clone())
        .ok_or_else(expired_ticket)?;
    let account = state.account(&username).ok_or_else(expired_ticket)?;
    account.check_key_changes()?;
    let enroll = |kind, message: &[u8]| {
        state
            .gateway
            .auth_service()
            .start_enrollment(&username, kind, message)
            .map_err(|e| login_error(kind, e))
    };
    Ok(ClientWireResponseProto {
        auth: Some(AuthResponseProto {
            opaque_message: enroll(CredentialKind::Password, &auth.opaque_message)?,
            opaque_recovery_message: enroll(
                CredentialKind::RecoveryKey,
                &auth.opaque_recovery_message,
            )?,
            ..AuthResponseProto::default()
        }),
        ..ok_response()
    })
}

/// Задает новый пароль и сразу меняет ключи аккаунта: сброс нужен, когда пароль потерян или
/// украден, а с украденным паролем уходят и ключи. Ключ восстановления остается прежним.
pub fn finish_reset(
    state: &GatewayState,
    req: ClientWireRequestProto,
) -> Result<PublicOutcome, String> {
    let auth = req.auth.ok_or("Некорректный запрос входа")?;
    let (Some(keys), Some(password_vault), Some(recovery_vault), Some(previous_master)) = (
        auth.public_keys.clone(),
        auth.password_vault.clone(),
        auth.recovery_vault.clone(),
        auth.previous_master.clone(),
    ) else {
        return Err("Некорректный запрос смены пароля".to_string());
    };
    // Прежние личные данные мог испортить тот, кто украл пароль, поэтому они заводятся заново
    let private_data = req
        .private_data
        .filter(|blob| private_data::is_first(blob, &keys))
        .ok_or("Некорректный запрос смены пароля")?;
    // Разрешение одноразовое
    let (_, ticket) = state
        .reset_tickets
        .remove(&ticket_id(&auth)?)
        .filter(|(_, ticket)| GatewayState::now_ms() < ticket.expires_at_ms)
        .ok_or_else(expired_ticket)?;
    let account = state.account(&ticket.username).ok_or_else(expired_ticket)?;
    let recovery = AccountRecovery {
        keys,
        previous_master,
        private_data,
        password: NewPassword {
            record: auth.opaque_message,
            vault: password_vault,
        },
        recovery: NewPassword {
            record: auth.opaque_recovery_message,
            vault: recovery_vault,
        },
    };
    let replaced = state.replace_keys(&account, recovery);
    state
        .reset_tickets
        .retain(|_, other| other.username != account.username);
    // И при неудаче тоже: сброс начинают, когда аккаунт взломан
    state.sessions.revoke_user(&account.username);
    replaced?;
    Ok(PublicOutcome {
        response: account_response(&account),
        signed_in: Some(SignedIn::with_new_password(ticket.username)),
    })
}

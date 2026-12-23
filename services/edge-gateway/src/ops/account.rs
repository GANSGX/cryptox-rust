//! Вход, регистрация, восстановление пароля и перенос на новое устройство.

use super::{OpResult, ok_response, password_policy};
use crate::state::{ClientDeviceEnclave, GatewayState, NewAccount};
use auth_vault_svc::AuthVaultError;
use cryptox_core::CloudKeyVault;
use cryptox_proto::{ClientWireRequestProto, ClientWireResponseProto, DeviceId, EncryptionPolicy};
use dashmap::DashMap;
use std::sync::{
    Arc, RwLock,
    atomic::{AtomicU64, Ordering},
};

/// Одинаковый ответ для неизвестного логина и неверного пароля, чтобы по нему нельзя было искать аккаунты.
const BAD_CREDENTIALS: &str = "Неверный логин или пароль";
const MAX_DISPLAY_NAME_CHARS: usize = 64;
const MAX_EMAIL_BYTES: usize = 254;

fn account_response(enclave: &ClientDeviceEnclave) -> ClientWireResponseProto {
    ClientWireResponseProto {
        username: enclave.username.clone(),
        display_name: enclave.display_name.clone(),
        device_number: enclave.device_number,
        vault_version: enclave.vault_version.load(Ordering::Relaxed),
        ..ok_response()
    }
}

fn login_error(e: AuthVaultError) -> String {
    match e {
        AuthVaultError::InvalidCredentials | AuthVaultError::UserNotFound => {
            BAD_CREDENTIALS.to_string()
        }
        AuthVaultError::AccountTemporarilyLocked { .. } => {
            "Слишком много неудачных попыток. Попробуйте через 5 минут".to_string()
        }
        other => {
            tracing::warn!(error = %other, "вход не выполнен");
            "Вход временно недоступен, попробуйте позже".to_string()
        }
    }
}

pub fn login(state: &GatewayState, req: &ClientWireRequestProto) -> OpResult {
    if req.password.is_empty() {
        return Err("Введите пароль от аккаунта".to_string());
    }
    let username = state.resolve_identifier(&req.caller_username);
    let enclave = state.enclave(&username).ok_or(BAD_CREDENTIALS)?;
    let auth = state.gateway.auth_service();
    let now_ms = GatewayState::now_ms();

    let challenge = auth
        .issue_login_challenge(state.tenant_id, &username, now_ms)
        .map_err(login_error)?;
    let signed = CloudKeyVault::sign_login_challenge(
        &challenge,
        req.password.as_bytes(),
        DeviceId::new_v7(),
    )
    .map_err(|e| {
        tracing::error!(error = %e, "не удалось подписать вызов входа");
        "Ошибка входа, попробуйте еще раз".to_string()
    })?;
    auth.verify_login_and_fetch_vault(&signed, now_ms + 1)
        .map_err(login_error)?;

    // Аккаунты со старыми слабыми параметрами усиливаются при первом же входе
    if challenge.argon2_m_cost_kib < state.password_profile.m_cost_kib
        && let Err(e) = state.set_password(&enclave, &req.password)
    {
        tracing::warn!(error = %e, "не удалось усилить хэш пароля");
    }
    Ok(account_response(&enclave))
}

fn validate_email(email: &str) -> Result<(), String> {
    let valid = email.split_once('@').is_some_and(|(local, domain)| {
        !local.is_empty()
            && domain.contains('.')
            && !domain.contains('@')
            && !domain.starts_with('.')
            && !domain.ends_with('.')
    });
    if valid && email.len() <= MAX_EMAIL_BYTES && !email.contains(char::is_whitespace) {
        return Ok(());
    }
    Err("Укажите корректный адрес электронной почты".to_string())
}

fn validate_username(raw: &str) -> Result<String, String> {
    let username = raw.trim().trim_start_matches('@').to_ascii_lowercase();
    if username.len() < 3 {
        return Err("Минимум 3 символа".to_string());
    }
    if username.len() > 32
        || !username
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_')
    {
        return Err("Только латиница, цифры и _ (до 32 символов)".to_string());
    }
    Ok(username)
}

pub fn register(state: &GatewayState, req: &ClientWireRequestProto) -> OpResult {
    let username = validate_username(&req.caller_username)?;
    let email = req.email.trim().to_ascii_lowercase();
    if !email.is_empty() {
        validate_email(&email)?;
    }
    password_policy::validate(&req.password)?;
    let display_name = match req.display_name.trim() {
        "" => username.as_str(),
        name if name.chars().count() > MAX_DISPLAY_NAME_CHARS => {
            return Err("Имя слишком длинное (до 64 символов)".to_string());
        }
        name => name,
    };

    let (username, recovery_key) = state.create_account(&NewAccount {
        username: &username,
        display_name,
        email: &email,
        password: &req.password,
    })?;
    Ok(ClientWireResponseProto {
        username,
        display_name: display_name.to_string(),
        recovery_key,
        device_number: 1,
        vault_version: 1,
        ..ok_response()
    })
}

pub fn check_username(state: &GatewayState, req: &ClientWireRequestProto) -> OpResult {
    let username = validate_username(&req.caller_username)?;
    if state.client_enclaves.contains_key(&username) {
        return Err("Имя пользователя уже занято".to_string());
    }
    Ok(ClientWireResponseProto {
        username,
        ..ok_response()
    })
}

pub fn recover_password(state: &GatewayState, req: &ClientWireRequestProto) -> OpResult {
    const BAD_KEY: &str = "Неверный логин или ключ восстановления";
    password_policy::validate(&req.password)?;
    let username = state.resolve_identifier(&req.caller_username);
    let enclave = state.enclave(&username).ok_or(BAD_KEY)?;
    let key = req.recovery_key.trim().to_ascii_uppercase();
    CloudKeyVault::unlock_from_cloud_blob(
        &enclave.recovery_vault_blob,
        key.as_bytes(),
        DeviceId::new_v7(),
        EncryptionPolicy::StrictZeroKnowledge,
        None,
    )
    .map_err(|_| BAD_KEY.to_string())?;
    state.set_password(&enclave, &req.password)?;
    Ok(account_response(&enclave))
}

/// Восстанавливает ключи и сессии чатов из резервного сейфа, как это делает новое устройство.
pub fn sync_new_device(state: &GatewayState, req: &ClientWireRequestProto) -> OpResult {
    let old = state
        .enclave(&req.caller_username)
        .ok_or("Сотрудник не найден")?;
    let vault = state
        .persisted_accounts
        .get(&old.username)
        .and_then(|acc| acc.recovery_vault_blob.clone())
        .unwrap_or_else(|| old.recovery_vault_blob.clone());
    let (identity, restored) = CloudKeyVault::unlock_from_cloud_blob(
        &vault,
        old.recovery_key.as_bytes(),
        DeviceId::new_v7(),
        EncryptionPolicy::StrictZeroKnowledge,
        None,
    )
    .map_err(|_| "Не удалось расшифровать сейф ключей для нового устройства".to_string())?;

    let sessions = DashMap::new();
    for session in restored {
        let owner = old
            .sessions
            .iter()
            .find(|known| known.channel_id() == session.channel_id())
            .map(|known| known.key().clone());
        if let Some(peer) = owner {
            sessions.insert(peer, session);
        }
    }

    let token = state
        .gateway
        .auth_service()
        .mint_restored_session_token(
            state.tenant_id,
            identity.user_id(),
            identity.device_id(),
            GatewayState::now_ms(),
        )
        .map_err(|e| e.to_string())?;
    let synced = Arc::new(ClientDeviceEnclave {
        username: old.username.clone(),
        display_name: old.display_name.clone(),
        identity,
        service_token: RwLock::new(token),
        device_number: old.device_number.saturating_add(1),
        vault_version: AtomicU64::new(old.vault_version.load(Ordering::Relaxed)),
        recovery_key: old.recovery_key.clone(),
        recovery_vault_blob: vault,
        sessions,
    });
    state
        .client_enclaves
        .insert(old.username.clone(), Arc::clone(&synced));
    Ok(account_response(&synced))
}

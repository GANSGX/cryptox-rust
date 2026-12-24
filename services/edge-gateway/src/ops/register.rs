//! Регистрация. Ключи, пароль и ключ восстановления создаются на устройстве.

use super::{OpResult, PublicOutcome, SignedIn, account_response, ok_response, private_data};
use crate::state::{GatewayState, NewAccount, NewPassword};
use cryptox_proto::{
    AuthResponseProto, ClientWireRequestProto, ClientWireResponseProto, CredentialKind,
};

const MAX_DISPLAY_NAME_CHARS: usize = 64;
const MAX_EMAIL_BYTES: usize = 254;

fn normalize_email(raw: &str) -> Result<String, String> {
    let email = raw.trim().to_ascii_lowercase();
    let is_valid = email.split_once('@').is_some_and(|(local, domain)| {
        !local.is_empty()
            && domain.contains('.')
            && !domain.contains('@')
            && !domain.starts_with('.')
            && !domain.ends_with('.')
    });
    if email.is_empty()
        || is_valid && email.len() <= MAX_EMAIL_BYTES && !email.contains(char::is_whitespace)
    {
        return Ok(email);
    }
    Err("Укажите корректный адрес электронной почты".to_string())
}

fn normalize_username(raw: &str) -> Result<String, String> {
    let username = raw.trim().trim_start_matches('@').to_ascii_lowercase();
    if username.len() < 3 {
        return Err("Минимум 3 символа".to_string());
    }
    let is_valid = username
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'_');
    if username.len() > 32 || !is_valid {
        return Err("Только латиница, цифры и _ (до 32 символов)".to_string());
    }
    Ok(username)
}

/// Управляющие и невидимые знаки: ими переворачивают текст и подделывают чужие имена.
/// Соединитель `U+200D` нужен составным эмодзи.
const fn is_deceptive(c: char) -> bool {
    c.is_control()
        || matches!(
            c,
            '\u{200B}' | '\u{200C}' | '\u{200E}' | '\u{200F}' | '\u{2028}'..='\u{202E}'
                | '\u{2060}'..='\u{206F}' | '\u{FEFF}'
        )
}

fn free_username(state: &GatewayState, raw: &str) -> Result<String, String> {
    let username = normalize_username(raw)?;
    if state.accounts.contains_key(&username) {
        return Err("Имя пользователя уже занято".to_string());
    }
    Ok(username)
}

pub fn check_username(state: &GatewayState, req: &ClientWireRequestProto) -> OpResult {
    Ok(ClientWireResponseProto {
        username: free_username(state, &req.caller_username)?,
        ..ok_response()
    })
}

/// Отвечает на первые сообщения для пароля и ключа восстановления. Ничего не сохраняет.
pub fn start(state: &GatewayState, req: &ClientWireRequestProto) -> OpResult {
    let auth = req.auth.as_ref().ok_or("Некорректный запрос регистрации")?;
    let username = free_username(state, &req.caller_username)?;
    let email = normalize_email(&auth.email)?;
    if !email.is_empty() && state.email_to_username.contains_key(&email) {
        return Err("Аккаунт с такой электронной почтой уже зарегистрирован".to_string());
    }
    let enroll = |kind, message: &[u8]| {
        state
            .gateway
            .auth_service()
            .start_enrollment(&username, kind, message)
            .map_err(|e| {
                tracing::warn!(error = %e, "регистрация не начата");
                "Регистрация временно недоступна, попробуйте позже".to_string()
            })
    };
    Ok(ClientWireResponseProto {
        auth: Some(AuthResponseProto {
            opaque_message: enroll(CredentialKind::Password, &auth.opaque_message)?,
            opaque_recovery_message: enroll(
                CredentialKind::RecoveryKey,
                &auth.opaque_recovery_message,
            )?,
            tenant_id: state.tenant_id.to_vec(),
            ..AuthResponseProto::default()
        }),
        username: username.clone(),
        ..ok_response()
    })
}

pub fn finish(state: &GatewayState, req: ClientWireRequestProto) -> Result<PublicOutcome, String> {
    let auth = req.auth.ok_or("Некорректный запрос регистрации")?;
    let (Some(keys), Some(password_vault), Some(recovery_vault)) =
        (auth.public_keys, auth.password_vault, auth.recovery_vault)
    else {
        return Err("Некорректный запрос регистрации".to_string());
    };
    // Личные данные есть у аккаунта с первой минуты. Поэтому пустой ответ сервера на новом
    // устройстве означает, что он их скрывает
    let private_data = req
        .private_data
        .filter(|blob| private_data::is_acceptable(blob, &keys.tenant_id, &keys.user_id))
        .ok_or("Некорректные данные аккаунта")?;
    if free_username(state, &keys.username)? != keys.username {
        return Err("Некорректные данные аккаунта".to_string());
    }
    let display_name = match auth.display_name.trim() {
        "" => keys.username.clone(),
        name if name.chars().count() > MAX_DISPLAY_NAME_CHARS => {
            return Err("Имя слишком длинное (до 64 символов)".to_string());
        }
        name if name.chars().any(is_deceptive) => {
            return Err("В имени есть недопустимые символы".to_string());
        }
        name => name.to_string(),
    };
    let account = state.create_account(NewAccount {
        keys,
        display_name,
        email: normalize_email(&auth.email)?,
        password: NewPassword {
            record: auth.opaque_message,
            vault: password_vault,
        },
        recovery: NewPassword {
            record: auth.opaque_recovery_message,
            vault: recovery_vault,
        },
        private_data,
    })?;
    Ok(PublicOutcome {
        response: account_response(&account),
        signed_in: Some(SignedIn::with_new_password(account.username.clone())),
    })
}

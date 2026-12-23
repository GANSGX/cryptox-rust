//! Регистрация, вход и смена пароля.

use crate::{Account, input, key_chain, millis, previous_masters, text, vault};
use cryptox_e2ee::{
    AccountKeys,
    password::{Enrollment, Login, UnlockedLogin, new_recovery_key},
};
use cryptox_proto::{CredentialKind, TenantId};
use prost::Message;
use wasm_bindgen::prelude::wasm_bindgen;

const fn kind(is_recovery: bool) -> CredentialKind {
    if is_recovery {
        CredentialKind::RecoveryKey
    } else {
        CredentialKind::Password
    }
}

/// Запись для сервера и сейф, который открывается новым паролем или ключом восстановления.
#[wasm_bindgen(getter_with_clone)]
pub struct Credential {
    pub record: Vec<u8>,
    pub vault: Vec<u8>,
}

fn finish(
    enrollment: Enrollment,
    account: &AccountKeys,
    reply: &[u8],
) -> Result<Credential, String> {
    let done = enrollment.finish(account, reply).map_err(text)?;
    Ok(Credential {
        record: done.record,
        vault: done.vault.encode_to_vec(),
    })
}

/// Установка нового пароля или ключа восстановления.
#[wasm_bindgen]
pub struct CredentialSetup {
    enrollment: Option<Enrollment>,
    message: Vec<u8>,
}

#[wasm_bindgen]
impl CredentialSetup {
    #[wasm_bindgen(constructor)]
    pub fn new(secret: &str, is_recovery: bool) -> Result<CredentialSetup, String> {
        let (enrollment, message) = Enrollment::start(kind(is_recovery), secret).map_err(text)?;
        Ok(Self {
            enrollment: Some(enrollment),
            message,
        })
    }

    #[wasm_bindgen(getter)]
    #[must_use]
    pub fn message(&self) -> Vec<u8> {
        self.message.clone()
    }

    pub fn finish(&mut self, account: &Account, reply: &[u8]) -> Result<Credential, String> {
        let enrollment = self.enrollment.take().ok_or_else(input("шаг установки"))?;
        finish(enrollment, &account.0, reply)
    }
}

#[wasm_bindgen]
#[must_use]
pub fn generate_recovery_key() -> String {
    new_recovery_key()
}

#[wasm_bindgen]
pub fn create_account(tenant_id: &[u8], username: &str, now_ms: f64) -> Result<Account, String> {
    let tenant = TenantId::from_slice(tenant_id).map_err(|e| e.to_string())?;
    AccountKeys::generate(tenant, username, millis(now_ms))
        .map(Account)
        .map_err(text)
}

/// Вход по паролю или ключу восстановления.
#[wasm_bindgen]
pub struct LoginFlow {
    login: Option<Login>,
    unlocked: Option<UnlockedLogin>,
    message: Vec<u8>,
}

#[wasm_bindgen]
impl LoginFlow {
    #[wasm_bindgen(constructor)]
    pub fn new(secret: &str, is_recovery: bool) -> Result<LoginFlow, String> {
        let (login, message) = Login::start(kind(is_recovery), secret).map_err(text)?;
        Ok(Self {
            login: Some(login),
            unlocked: None,
            message,
        })
    }

    #[wasm_bindgen(getter)]
    #[must_use]
    pub fn message(&self) -> Vec<u8> {
        self.message.clone()
    }

    /// Возвращает доказательство для сервера. Неверный пароль обнаруживается уже здесь.
    pub fn prove(&mut self, reply: &[u8]) -> Result<Vec<u8>, String> {
        let login = self.login.take().ok_or_else(input("шаг входа"))?;
        let (unlocked, proof) = login.finish(reply).map_err(text)?;
        self.unlocked = Some(unlocked);
        Ok(proof)
    }

    pub fn open_account(
        &self,
        public_keys: &[u8],
        previous: &[u8],
        sealed: &[u8],
    ) -> Result<Account, String> {
        let chain = key_chain(public_keys)?;
        self.unlocked
            .as_ref()
            .ok_or_else(input("шаг входа"))?
            .open_vault(&chain, &previous_masters(previous)?, &vault(sealed)?)
            .map(Account)
            .map_err(text)
    }
}

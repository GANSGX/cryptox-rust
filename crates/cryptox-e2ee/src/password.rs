//! Вход без передачи пароля: `OPAQUE` (RFC 9807).
//!
//! Сервер участвует в вычислении ключа, но не видит ни пароль, ни результат. Ключ восстановления
//! работает так же: это второй способ входа со своим сейфом.

use crate::{
    AccountKeys, E2eeError, KeyChain,
    vault::{open_master, seal_master},
};
use argon2::{Algorithm, Argon2, Params, Version};
use cryptox_proto::{CredentialKind, EncryptedVaultBlob};
use opaque_ke::{
    CipherSuite, ClientLogin, ClientLoginFinishParameters, ClientRegistration,
    ClientRegistrationFinishParameters, CredentialResponse, RegistrationResponse, Ristretto255,
    TripleDh, errors::ProtocolError,
};
use rand_core::{OsRng, RngCore};
use zeroize::Zeroizing;

/// Общий для клиента и сервера набор алгоритмов.
pub struct OpaqueSuite;

impl CipherSuite for OpaqueSuite {
    type OprfCs = Ristretto255;
    type KeyExchange = TripleDh<Ristretto255, sha2::Sha512>;
    type Ksf = Argon2<'static>;
}

/// Привязывает вход к этому протоколу.
pub const LOGIN_CONTEXT: &[u8] = b"cryptox.login.v1";

/// Имя записи `OPAQUE`: у пароля и ключа восстановления одного человека они разные.
#[must_use]
pub fn credential_id(kind: CredentialKind, username: &str) -> Vec<u8> {
    format!("{}:{username}", kind.label()).into_bytes()
}

/// Дорогое вычисление на устройстве. Оно замедляет перебор, если украдут базу сервера.
fn stretching() -> Result<Argon2<'static>, E2eeError> {
    const MEMORY_KIB: u32 = 64 * 1024;
    const PASSES: u32 = 3;
    Params::new(MEMORY_KIB, PASSES, 1, None)
        .map(|params| Argon2::new(Algorithm::Argon2id, Version::V0x13, params))
        .map_err(|_| E2eeError::Internal)
}

fn server_reply(_: ProtocolError) -> E2eeError {
    E2eeError::InvalidInput("ответ сервера")
}

/// Ключ восстановления: 80 случайных бит в виде `CX-XXXX-XXXX-XXXX-XXXX`.
#[must_use]
pub fn new_recovery_key() -> String {
    const CHARSET: &[u8; 32] = b"23456789ABCDEFGHJKLMNPQRSTUVWXYZ";
    let mut raw = [0u8; 16];
    OsRng.fill_bytes(&mut raw);
    let mut key = String::from("CX");
    for (idx, byte) in raw.iter().enumerate() {
        if idx % 4 == 0 {
            key.push('-');
        }
        key.push(char::from(CHARSET[usize::from(byte % 32)]));
    }
    key
}

/// Приводит секрет к одному виду: лишние пробелы и регистр ключа восстановления не важны.
fn normalize(kind: CredentialKind, secret: &str) -> Zeroizing<Vec<u8>> {
    Zeroizing::new(match kind {
        CredentialKind::Password => secret.as_bytes().to_vec(),
        CredentialKind::RecoveryKey => secret
            .chars()
            .filter(char::is_ascii_alphanumeric)
            .map(|c| c.to_ascii_uppercase())
            .collect::<String>()
            .into_bytes(),
    })
}

/// Латиница, цифры, пробел и знаки с обычной клавиатуры. Сервер пароля не видит, поэтому правило
/// действует здесь, одинаково для всех приложений.
fn is_latin(password: &str) -> bool {
    password.bytes().all(|byte| (b' '..=b'~').contains(&byte))
}

/// Установка пароля или ключа восстановления.
pub struct Enrollment {
    kind: CredentialKind,
    secret: Zeroizing<Vec<u8>>,
    state: ClientRegistration<OpaqueSuite>,
}

/// Что отправить серверу в конце установки.
pub struct EnrolledCredential {
    pub record: Vec<u8>,
    pub vault: EncryptedVaultBlob,
}

impl Enrollment {
    /// Возвращает первое сообщение серверу.
    pub fn start(kind: CredentialKind, secret: &str) -> Result<(Self, Vec<u8>), E2eeError> {
        if kind == CredentialKind::Password && !is_latin(secret) {
            return Err(E2eeError::PasswordNotLatin);
        }
        let secret = normalize(kind, secret);
        let started = ClientRegistration::<OpaqueSuite>::start(&mut OsRng, &secret)
            .map_err(|_| E2eeError::Internal)?;
        let enrollment = Self {
            kind,
            secret,
            state: started.state,
        };
        Ok((enrollment, started.message.serialize().to_vec()))
    }

    /// Запирает главный секрет аккаунта новым способом входа.
    pub fn finish(
        self,
        account: &AccountKeys,
        response: &[u8],
    ) -> Result<EnrolledCredential, E2eeError> {
        let response = RegistrationResponse::deserialize(response).map_err(server_reply)?;
        let ksf = stretching()?;
        let params = ClientRegistrationFinishParameters {
            ksf: Some(&ksf),
            ..ClientRegistrationFinishParameters::default()
        };
        let done = self
            .state
            .finish(&mut OsRng, &self.secret, response, params)
            .map_err(server_reply)?;
        Ok(EnrolledCredential {
            vault: seal_master(account, self.kind, &done.export_key)?,
            record: done.message.serialize().to_vec(),
        })
    }
}

/// Вход по паролю или ключу восстановления.
pub struct Login {
    kind: CredentialKind,
    secret: Zeroizing<Vec<u8>>,
    state: ClientLogin<OpaqueSuite>,
}

/// Подтвержденный вход: ключ сейфа уже есть, осталось получить сам сейф.
pub struct UnlockedLogin {
    kind: CredentialKind,
    export_key: Zeroizing<Vec<u8>>,
}

impl Login {
    pub fn start(kind: CredentialKind, secret: &str) -> Result<(Self, Vec<u8>), E2eeError> {
        let secret = normalize(kind, secret);
        let started = ClientLogin::<OpaqueSuite>::start(&mut OsRng, &secret)
            .map_err(|_| E2eeError::Internal)?;
        let login = Self {
            kind,
            secret,
            state: started.state,
        };
        Ok((login, started.message.serialize().to_vec()))
    }

    /// Проверяет ответ сервера. Возвращает сообщение, которое доказывает знание секрета.
    pub fn finish(self, response: &[u8]) -> Result<(UnlockedLogin, Vec<u8>), E2eeError> {
        let response = CredentialResponse::deserialize(response).map_err(server_reply)?;
        let ksf = stretching()?;
        let params = ClientLoginFinishParameters {
            context: Some(LOGIN_CONTEXT),
            ksf: Some(&ksf),
            ..ClientLoginFinishParameters::default()
        };
        let done = self
            .state
            .finish(&mut OsRng, &self.secret, response, params)
            .map_err(|_| E2eeError::WrongCredential)?;
        let unlocked = UnlockedLogin {
            kind: self.kind,
            export_key: Zeroizing::new(done.export_key.to_vec()),
        };
        Ok((unlocked, done.message.serialize().to_vec()))
    }
}

impl UnlockedLogin {
    pub fn open_vault(
        &self,
        chain: &KeyChain,
        previous_masters: &[EncryptedVaultBlob],
        vault: &EncryptedVaultBlob,
    ) -> Result<AccountKeys, E2eeError> {
        open_master(chain, previous_masters, self.kind, &self.export_key, vault)
    }
}

#[cfg(test)]
mod tests {
    use super::stretching;

    /// Не слабее рекомендаций RFC 9106 для устройств с небольшой памятью: 64 МБ и три прохода.
    #[test]
    fn guessing_a_password_stays_expensive() {
        let cost = stretching().map(|ksf| {
            let params = ksf.params();
            (params.m_cost(), params.t_cost(), params.p_cost())
        });
        assert_eq!(cost, Ok((65_536, 3, 1)));
    }
}

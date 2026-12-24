//! Вход в два шага.

use crate::{
    AuthVaultError, AuthVaultService, CredentialsVersion, DeviceNonce, LOGIN_TTL_MS,
    MAX_PENDING_LOGINS, attempts::AttemptKey,
};
use cryptox_e2ee::password::{LOGIN_CONTEXT, OpaqueSuite, credential_id};
use cryptox_proto::{CredentialKind, TenantId, UserId};
use opaque_ke::{
    CredentialFinalization, CredentialRequest, Identifiers, ServerLogin, ServerLoginParameters,
    ServerRegistration,
};
use rand_core::{OsRng, RngCore};

pub const LOGIN_ID_LEN: usize = 32;

pub(crate) struct PendingLogin {
    state: ServerLogin<OpaqueSuite>,
    /// `None` для неизвестного пользователя: такой вход никогда не завершится успехом.
    account: Option<(UserId, CredentialsVersion)>,
    tenant_id: TenantId,
    username: String,
    kind: CredentialKind,
    /// Счетчик попыток, который обнулит успешный вход.
    counted: Option<AttemptKey>,
    expires_at_ms: u64,
}

/// Первый шаг входа.
pub struct LoginAttempt<'a> {
    pub tenant_id: TenantId,
    pub username: &'a str,
    pub kind: CredentialKind,
    /// Сообщение `OPAQUE` устройства.
    pub message: &'a [u8],
    /// Метка устройства, с которого в этот аккаунт уже входили.
    pub device: Option<DeviceNonce>,
}

pub struct StartedLogin {
    pub login_id: [u8; LOGIN_ID_LEN],
    pub message: Vec<u8>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct FinishedLogin {
    pub tenant_id: TenantId,
    pub user_id: UserId,
    pub username: String,
    pub kind: CredentialKind,
    /// С каким паролем вошли: его могли сменить, пока открывалась сессия.
    pub version: CredentialsVersion,
}

fn parameters() -> ServerLoginParameters<'static, 'static> {
    ServerLoginParameters {
        context: Some(LOGIN_CONTEXT),
        identifiers: Identifiers::default(),
    }
}

impl AuthVaultService {
    /// Удаляет устаревшие входы и счетчики попыток.
    pub fn prune_expired(&self, now_ms: u64) {
        self.pending.retain(|_, login| now_ms < login.expires_at_ms);
        self.attempts.prune(now_ms);
    }

    /// Попытки с ключом восстановления не считаются: он случайный, 80 бит перебором не найти.
    /// Поэтому закрыть хозяину и этот путь нельзя.
    fn count_attempt(
        &self,
        attempt: &LoginAttempt<'_>,
        now_ms: u64,
    ) -> Result<Option<AttemptKey>, AuthVaultError> {
        if attempt.kind == CredentialKind::RecoveryKey {
            return Ok(None);
        }
        let key = AttemptKey {
            tenant_id: attempt.tenant_id,
            username: attempt.username.to_string(),
            device: attempt.device,
        };
        self.attempts.count(key, now_ms).map(Some)
    }

    pub fn start_login(
        &self,
        attempt: &LoginAttempt<'_>,
        now_ms: u64,
    ) -> Result<StartedLogin, AuthVaultError> {
        self.check_available()?;
        let request = CredentialRequest::<OpaqueSuite>::deserialize(attempt.message)
            .map_err(|_| AuthVaultError::InvalidCredentials)?;
        if self.pending.len() >= MAX_PENDING_LOGINS {
            self.prune_expired(now_ms);
            if self.pending.len() >= MAX_PENDING_LOGINS {
                return Err(AuthVaultError::TooManyPendingLogins);
            }
        }
        let counted = self.count_attempt(attempt, now_ms)?;
        let key = (attempt.tenant_id, attempt.username.to_string());
        let credential = credential_id(attempt.kind, attempt.username);

        let known = self.accounts.get(&key).and_then(|account| {
            let record = match attempt.kind {
                CredentialKind::Password => &account.password_record,
                CredentialKind::RecoveryKey => &account.recovery_record,
            };
            ServerRegistration::<OpaqueSuite>::deserialize(record)
                .ok()
                .map(|record| (record, (account.user_id, account.version)))
        });
        let (record, account) = known.unzip();
        let started = ServerLogin::start(
            &mut OsRng,
            &self.opaque_setup(),
            record,
            request,
            &credential,
            parameters(),
        )
        .map_err(|_| AuthVaultError::InvalidCredentials)?;

        let mut login_id = [0u8; LOGIN_ID_LEN];
        OsRng.fill_bytes(&mut login_id);
        self.pending.insert(
            login_id,
            PendingLogin {
                state: started.state,
                account,
                tenant_id: key.0,
                username: key.1,
                kind: attempt.kind,
                counted,
                expires_at_ms: now_ms.saturating_add(LOGIN_TTL_MS),
            },
        );
        Ok(StartedLogin {
            login_id,
            message: started.message.serialize().to_vec(),
        })
    }

    /// Проверяет доказательство. Номер входа одноразовый.
    pub fn finish_login(
        &self,
        login_id: &[u8],
        proof: &[u8],
        now_ms: u64,
    ) -> Result<FinishedLogin, AuthVaultError> {
        self.check_available()?;
        let login_id: [u8; LOGIN_ID_LEN] = login_id
            .try_into()
            .map_err(|_| AuthVaultError::LoginNotFound)?;
        let (_, login) = self
            .pending
            .remove(&login_id)
            .filter(|(_, login)| now_ms < login.expires_at_ms)
            .ok_or(AuthVaultError::LoginNotFound)?;
        let proof = CredentialFinalization::<OpaqueSuite>::deserialize(proof)
            .map_err(|_| AuthVaultError::InvalidCredentials)?;
        login
            .state
            .finish(proof, parameters())
            .map_err(|_| AuthVaultError::InvalidCredentials)?;
        let (user_id, version) = login.account.ok_or(AuthVaultError::InvalidCredentials)?;
        if !self.is_current(login.tenant_id, &login.username, version) {
            return Err(AuthVaultError::InvalidCredentials);
        }
        if self.verifier.is_user_revoked(login.tenant_id, user_id) {
            return Err(AuthVaultError::SessionRevoked);
        }
        if let Some(key) = &login.counted {
            self.attempts.forget(key);
        }
        Ok(FinishedLogin {
            tenant_id: login.tenant_id,
            user_id,
            username: login.username,
            kind: login.kind,
            version,
        })
    }
}

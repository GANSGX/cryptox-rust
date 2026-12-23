//! Вход в два шага.
//!
//! Попыткой считается каждое начало входа. Подбирающий пароль узнает результат у себя и второй
//! шаг не отправляет, поэтому считать только неудачные завершения бесполезно.

use crate::{
    ACCOUNT_LOCKOUT_DURATION_MS, ATTEMPT_WINDOW_MS, AuthVaultError, AuthVaultService, LOGIN_TTL_MS,
    MAX_FAILED_LOGIN_ATTEMPTS, MAX_PENDING_LOGINS,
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
    user_id: Option<UserId>,
    tenant_id: TenantId,
    username: String,
    kind: CredentialKind,
    expires_at_ms: u64,
}

#[derive(Clone, Copy, Default)]
pub(crate) struct Attempts {
    count: u32,
    window_start_ms: u64,
    locked_until_ms: u64,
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
        self.attempts.retain(|_, a| {
            now_ms < a.locked_until_ms
                || now_ms.saturating_sub(a.window_start_ms) < ATTEMPT_WINDOW_MS
        });
    }

    fn count_attempt(&self, key: (TenantId, Vec<u8>), now_ms: u64) -> Result<(), AuthVaultError> {
        let mut attempts = self.attempts.entry(key).or_default();
        if now_ms < attempts.locked_until_ms {
            return Err(AuthVaultError::AccountTemporarilyLocked {
                locked_until_ms: attempts.locked_until_ms,
            });
        }
        if now_ms.saturating_sub(attempts.window_start_ms) >= ATTEMPT_WINDOW_MS {
            *attempts = Attempts {
                window_start_ms: now_ms,
                ..Attempts::default()
            };
        }
        if attempts.count >= MAX_FAILED_LOGIN_ATTEMPTS {
            let locked_until_ms = now_ms.saturating_add(ACCOUNT_LOCKOUT_DURATION_MS);
            *attempts = Attempts {
                locked_until_ms,
                window_start_ms: now_ms,
                count: 0,
            };
            return Err(AuthVaultError::AccountTemporarilyLocked { locked_until_ms });
        }
        attempts.count += 1;
        Ok(())
    }

    pub fn start_login(
        &self,
        tenant_id: TenantId,
        username: &str,
        kind: CredentialKind,
        request: &[u8],
        now_ms: u64,
    ) -> Result<StartedLogin, AuthVaultError> {
        self.check_available()?;
        let request = CredentialRequest::<OpaqueSuite>::deserialize(request)
            .map_err(|_| AuthVaultError::InvalidCredentials)?;
        if self.pending.len() >= MAX_PENDING_LOGINS || self.attempts.len() >= MAX_PENDING_LOGINS {
            self.prune_expired(now_ms);
            if self.pending.len() >= MAX_PENDING_LOGINS {
                return Err(AuthVaultError::TooManyPendingLogins);
            }
        }
        let key = (tenant_id, username.to_string());
        let credential = credential_id(kind, username);
        self.count_attempt((tenant_id, credential.clone()), now_ms)?;

        let known = self.accounts.get(&key).and_then(|account| {
            let record = match kind {
                CredentialKind::Password => &account.password_record,
                CredentialKind::RecoveryKey => &account.recovery_record,
            };
            ServerRegistration::<OpaqueSuite>::deserialize(record)
                .ok()
                .map(|record| (record, account.user_id))
        });
        let (record, user_id) = known.unzip();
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
                user_id,
                tenant_id,
                username: key.1,
                kind,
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
        let user_id = login.user_id.ok_or(AuthVaultError::InvalidCredentials)?;
        if self.verifier.is_user_revoked(login.tenant_id, user_id) {
            return Err(AuthVaultError::SessionRevoked);
        }
        self.attempts
            .remove(&(login.tenant_id, credential_id(login.kind, &login.username)));
        Ok(FinishedLogin {
            tenant_id: login.tenant_id,
            user_id,
            username: login.username,
            kind: login.kind,
        })
    }
}

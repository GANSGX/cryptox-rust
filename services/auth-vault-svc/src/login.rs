//! Вход по одноразовому вызову с защитой от перебора и повтора.

use crate::{
    ACCOUNT_LOCKOUT_DURATION_MS, AuthVaultError, AuthVaultService, DEFAULT_SESSION_TOKEN_TTL_MS,
    LOGIN_CHALLENGE_TTL_MS, MAX_FAILED_LOGIN_ATTEMPTS, MAX_PENDING_CHALLENGES,
    PendingLoginChallenge,
};
use cryptox_proto::{
    ChallengeId, DeviceId, EncryptedVaultBlob, LoginChallengeResponse, LoginVerifyRequest,
    SignedSessionToken, TenantId, TokenId, UserId,
};
use ed25519_dalek::{Signature, Signer, Verifier};
use rand_core::{OsRng, RngCore};

impl AuthVaultService {
    /// Очищает протухшие одноразовые челленджи входа (TTL Garbage Collector для защиты от OOM DoS).
    pub fn prune_expired_challenges(&self, now_ms: u64) -> usize {
        let before = self.pending_challenges.len();
        self.pending_challenges
            .retain(|_, v| now_ms < v.challenge_resp.expires_at_ms);
        before.saturating_sub(self.pending_challenges.len())
    }

    /// Шаг 1 входа на новом устройстве: выдает одноразовый криптографический вызов (`LoginChallengeResponse`)
    /// и параметры `Argon2id` облачного сейфа сотрудника.
    pub fn issue_login_challenge(
        &self,
        tenant_id: TenantId,
        username: &str,
        now_ms: u64,
    ) -> Result<LoginChallengeResponse, AuthVaultError> {
        self.check_available()?;

        let norm_username = Self::validate_username(username)?;
        let user_id = *self
            .username_index
            .get(&(tenant_id, norm_username))
            .ok_or(AuthVaultError::UserNotFound)?;

        // Проверяем, не заблокирован ли аккаунт из-за серии атак брутфорса (OWASP ASVS V2)
        if let Some(bf) = self.brute_force_tracker.get(&(tenant_id, user_id))
            && now_ms < bf.locked_until_ms
        {
            return Err(AuthVaultError::AccountTemporarilyLocked {
                locked_until_ms: bf.locked_until_ms,
            });
        }

        // Защита от OOM DoS через флуд челленджами: при достижении потолка запускаем TTL-очистку
        if self.pending_challenges.len() >= MAX_PENDING_CHALLENGES {
            let _ = self.prune_expired_challenges(now_ms);
            if self.pending_challenges.len() >= MAX_PENDING_CHALLENGES {
                return Err(AuthVaultError::TooManyPendingChallenges);
            }
        }

        let account = self
            .accounts_by_id
            .get(&(tenant_id, user_id))
            .ok_or(AuthVaultError::UserNotFound)?;

        let challenge_id = ChallengeId::new_v7();
        let mut nonce = vec![0u8; 32];
        OsRng.fill_bytes(&mut nonce);

        let resp = LoginChallengeResponse {
            challenge_id: challenge_id.to_vec(),
            tenant_id: tenant_id.to_vec(),
            user_id: user_id.to_vec(),
            argon2_salt: account.auth_argon2_salt.clone(),
            argon2_m_cost_kib: account.auth_m_cost_kib,
            argon2_t_cost: account.auth_t_cost,
            argon2_p_cost: account.auth_p_cost,
            challenge_nonce: nonce,
            expires_at_ms: now_ms.saturating_add(LOGIN_CHALLENGE_TTL_MS),
        };

        self.pending_challenges.insert(
            challenge_id,
            PendingLoginChallenge {
                challenge_resp: resp.clone(),
            },
        );

        Ok(resp)
    }

    /// Шаг 2 входа на новом устройстве: атомарно сжигает одноразовый челлендж (защита от Replay Attack),
    /// проверяет подпись `Ed25519` и возвращает `{ SignedSessionToken, EncryptedVaultBlob }`.
    pub fn verify_login_and_fetch_vault(
        &self,
        req: &LoginVerifyRequest,
        now_ms: u64,
    ) -> Result<(SignedSessionToken, EncryptedVaultBlob), AuthVaultError> {
        self.check_available()?;

        let challenge_id = ChallengeId::from_slice(&req.challenge_id)?;
        let tenant_id = TenantId::from_slice(&req.tenant_id)?;
        let user_id = UserId::from_slice(&req.user_id)?;
        let device_id = DeviceId::from_slice(&req.device_id)?;

        // Атомарное извлечение челленджа: повторный запрос с тем же challenge_id гарантированно получит None!
        let (_, pending) = self
            .pending_challenges
            .remove(&challenge_id)
            .ok_or(AuthVaultError::ChallengeNotFoundOrReplayed)?;

        if now_ms >= pending.challenge_resp.expires_at_ms {
            return Err(AuthVaultError::ChallengeExpired);
        }
        if pending.challenge_resp.tenant_id != req.tenant_id
            || pending.challenge_resp.user_id != req.user_id
        {
            return Err(AuthVaultError::UnauthorizedAccess);
        }

        let account = self
            .accounts_by_id
            .get(&(tenant_id, user_id))
            .ok_or(AuthVaultError::UserNotFound)?;

        if let Some(bf) = self.brute_force_tracker.get(&(tenant_id, user_id))
            && now_ms < bf.locked_until_ms
        {
            return Err(AuthVaultError::AccountTemporarilyLocked {
                locked_until_ms: bf.locked_until_ms,
            });
        }

        if self
            .verifier
            .revoked_users
            .contains(&(account.tenant_id, account.user_id))
        {
            return Err(AuthVaultError::SessionRevoked);
        }

        let sig_bytes: [u8; 64] = req
            .challenge_signature
            .as_slice()
            .try_into()
            .map_err(|_| AuthVaultError::InvalidCredentials)?;
        let signature = Signature::from_bytes(&sig_bytes);

        let transcript = pending
            .challenge_resp
            .canonical_challenge_transcript(device_id);
        if account
            .auth_verifying_key
            .verify(&transcript, &signature)
            .is_err()
        {
            // Фиксируем неудачную попытку входа для защиты от брутфорса (OWASP ASVS V2)
            let mut bf = self
                .brute_force_tracker
                .entry((tenant_id, user_id))
                .or_default();
            bf.failed_attempts = bf.failed_attempts.saturating_add(1);
            if bf.failed_attempts >= MAX_FAILED_LOGIN_ATTEMPTS {
                bf.locked_until_ms = now_ms.saturating_add(ACCOUNT_LOCKOUT_DURATION_MS);
                return Err(AuthVaultError::AccountTemporarilyLocked {
                    locked_until_ms: bf.locked_until_ms,
                });
            }
            return Err(AuthVaultError::InvalidCredentials);
        }

        // При успешном входе сбрасываем счетчик ошибок брутфорса
        self.brute_force_tracker.remove(&(tenant_id, user_id));

        let token = self.mint_session_token(tenant_id, user_id, device_id, now_ms);
        Ok((token, account.vault_blob.clone()))
    }

    /// Выпускает подписанный `SignedSessionToken` (`Ed25519`).
    pub(crate) fn mint_session_token(
        &self,
        tenant_id: TenantId,
        user_id: UserId,
        device_id: DeviceId,
        now_ms: u64,
    ) -> SignedSessionToken {
        let token_id = TokenId::new_v7();
        let mut token = SignedSessionToken {
            token_id: token_id.to_vec(),
            tenant_id: tenant_id.to_vec(),
            user_id: user_id.to_vec(),
            device_id: device_id.to_vec(),
            issued_at_ms: now_ms,
            expires_at_ms: now_ms.saturating_add(DEFAULT_SESSION_TOKEN_TTL_MS),
            ed25519_signature: Vec::new(),
        };
        let signing_bytes = token.canonical_signing_bytes();
        let sig: Signature = self.issuer_signing_key.sign(&signing_bytes);
        token.ed25519_signature = sig.to_bytes().to_vec();
        token
    }

    /// Выпускает сессионный токен при восстановлении зарегистрированного аккаунта с зашифрованного диска `redb` при старте сервера.
    pub fn mint_restored_session_token(
        &self,
        tenant_id: TenantId,
        user_id: UserId,
        device_id: DeviceId,
        now_ms: u64,
    ) -> Result<SignedSessionToken, AuthVaultError> {
        if !self.accounts_by_id.contains_key(&(tenant_id, user_id)) {
            return Err(AuthVaultError::UserNotFound);
        }
        if self.verifier.revoked_users.contains(&(tenant_id, user_id)) {
            return Err(AuthVaultError::SessionRevoked);
        }
        Ok(self.mint_session_token(tenant_id, user_id, device_id, now_ms))
    }
}

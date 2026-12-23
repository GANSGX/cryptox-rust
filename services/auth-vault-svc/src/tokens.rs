//! Выпуск внутренних токенов, с которыми шлюз обращается к остальным сервисам.

use crate::{AuthVaultError, AuthVaultService, DEFAULT_SESSION_TOKEN_TTL_MS};
use cryptox_proto::{DeviceId, SignedSessionToken, TenantId, TokenId, UserId};
use ed25519_dalek::Signer;

impl AuthVaultService {
    pub fn mint_session_token(
        &self,
        tenant_id: TenantId,
        user_id: UserId,
        device_id: DeviceId,
        now_ms: u64,
    ) -> Result<SignedSessionToken, AuthVaultError> {
        if !self.user_ids.contains_key(&(tenant_id, user_id)) {
            return Err(AuthVaultError::UserNotFound);
        }
        if self.verifier.is_user_revoked(tenant_id, user_id) {
            return Err(AuthVaultError::SessionRevoked);
        }
        let mut token = SignedSessionToken {
            token_id: TokenId::new_v7().to_vec(),
            tenant_id: tenant_id.to_vec(),
            user_id: user_id.to_vec(),
            device_id: device_id.to_vec(),
            issued_at_ms: now_ms,
            expires_at_ms: now_ms.saturating_add(DEFAULT_SESSION_TOKEN_TTL_MS),
            ed25519_signature: Vec::new(),
        };
        token.ed25519_signature = self
            .issuer_signing_key
            .sign(&token.canonical_signing_bytes())
            .to_bytes()
            .to_vec();
        Ok(token)
    }
}

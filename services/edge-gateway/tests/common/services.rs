//! Сервисы без HTTP: пользователи с внутренними токенами.

use auth_vault_svc::AuthVaultService;
use cryptox_e2ee::{
    AccountKeys, ChatKey, NewMessage, create_chat_key, password::Enrollment, seal_message,
};
use cryptox_proto::{
    CredentialKind, DeviceId, EncryptedEnvelope, RegisterUserRequest, SignedSessionToken, TenantId,
    UserId,
};
use edge_gateway::EdgeGateway;
use messaging_svc::MessagingService;
use presence_receipts_svc::PresenceReceiptsService;
use std::sync::{Arc, OnceLock};
use user_directory_svc::UserDirectoryService;

pub fn new_gateway() -> Arc<EdgeGateway> {
    let auth = Arc::new(AuthVaultService::new());
    let verifier = auth.export_autonomous_verifier();
    Arc::new(EdgeGateway::new(
        auth,
        Arc::new(UserDirectoryService::new(verifier.clone())),
        Arc::new(PresenceReceiptsService::new(verifier.clone())),
        Arc::new(MessagingService::new(verifier)),
    ))
}

pub struct Member {
    pub keys: AccountKeys,
    pub token: SignedSessionToken,
}

/// Запись входа одна на всех: этим тестам важны токены, а не пароль.
fn shared_record() -> Vec<u8> {
    static RECORD: OnceLock<Vec<u8>> = OnceLock::new();
    RECORD
        .get_or_init(|| {
            let kind = CredentialKind::Password;
            let (enrollment, request) = Enrollment::start(kind, "StrongPass#907").unwrap();
            let reply = AuthVaultService::new()
                .start_enrollment("shared", kind, &request)
                .unwrap();
            let keys = AccountKeys::generate(TenantId::new_v7(), "shared", 1).unwrap();
            enrollment.finish(&keys, &reply).unwrap().record
        })
        .clone()
}

pub fn onboard(gw: &EdgeGateway, tenant: TenantId, username: &str, now_ms: u64) -> Member {
    let keys = AccountKeys::generate(tenant, username, now_ms).unwrap();
    gw.auth_service()
        .register_user(&RegisterUserRequest {
            public_key_bundle: Some(keys.public().clone()),
            password_record: shared_record(),
            recovery_record: shared_record(),
        })
        .unwrap();
    let user_id = UserId::from_slice(&keys.public().user_id).unwrap();
    let token = gw
        .auth_service()
        .mint_session_token(tenant, user_id, DeviceId::new_v7(), now_ms)
        .unwrap();
    gw.directory_service()
        .publish_or_rotate_entry(&token, username, username, keys.public().clone(), now_ms)
        .unwrap();
    Member { keys, token }
}

pub fn chat_key(from: &Member, to: &Member, now_ms: u64) -> ChatKey {
    create_chat_key(&from.keys, to.keys.public(), 1, now_ms)
        .unwrap()
        .1
}

pub fn seal(from: &Member, key: &ChatKey, text: &str, now_ms: u64) -> EncryptedEnvelope {
    let message = NewMessage {
        payload: text.as_bytes(),
        media_ids: Vec::new(),
    };
    seal_message(&from.keys, key, message, None, now_ms).unwrap()
}

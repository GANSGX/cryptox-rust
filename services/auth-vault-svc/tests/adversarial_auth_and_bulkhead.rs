//! Вход, блокировка перебора и независимость токенов от работы сервиса.

#![allow(clippy::expect_used, clippy::unwrap_used)]

use auth_vault_svc::{
    AuthVaultError, AuthVaultService, FIRST_LOCKOUT_MS, FinishedLogin, LOGIN_TTL_MS, LoginAttempt,
    MAX_FAILED_LOGIN_ATTEMPTS,
};
use cryptox_e2ee::{
    AccountKeys,
    password::{Enrollment, Login},
};
use cryptox_proto::{
    CredentialKind, DeviceId, RegisterUserRequest, SignedSessionToken, TenantId, UserId,
};
use proptest::prelude::*;
use std::sync::LazyLock;

const NOW: u64 = 1_790_000_000_000;
const PASSWORD: &str = "StrongPass#907";
const RECOVERY: &str = "CX-ABCD-EFGH-JKLM-NPQR";

fn enroll(
    svc: &AuthVaultService,
    keys: &AccountKeys,
    kind: CredentialKind,
    secret: &str,
) -> Vec<u8> {
    let (enrollment, request) = Enrollment::start(kind, secret).unwrap();
    let username = &keys.public().username;
    let reply = svc.start_enrollment(username, kind, &request).unwrap();
    enrollment.finish(keys, &reply).unwrap().record
}

fn register(svc: &AuthVaultService, tenant: TenantId, username: &str) -> (AccountKeys, UserId) {
    let keys = AccountKeys::generate(tenant, username, NOW).unwrap();
    let request = RegisterUserRequest {
        public_key_bundle: Some(keys.public().clone()),
        password_record: enroll(svc, &keys, CredentialKind::Password, PASSWORD),
        recovery_record: enroll(svc, &keys, CredentialKind::RecoveryKey, RECOVERY),
    };
    let (_, user_id) = svc.register_user(&request).unwrap();
    assert_eq!(
        svc.register_user(&request).err(),
        Some(AuthVaultError::UserAlreadyExists)
    );
    (keys, user_id)
}

struct Proof {
    login_id: [u8; 32],
    message: Vec<u8>,
}

/// Первый шаг. `None` в доказательстве: устройство само обнаружило неверный пароль.
fn begin(
    svc: &AuthVaultService,
    tenant: TenantId,
    username: &str,
    (kind, secret): (CredentialKind, &str),
    now_ms: u64,
) -> Result<Option<Proof>, AuthVaultError> {
    let (login, request) = Login::start(kind, secret).unwrap();
    let attempt = LoginAttempt {
        tenant_id: tenant,
        username,
        kind,
        message: &request,
        device: None,
    };
    let started = svc.start_login(&attempt, now_ms)?;
    Ok(login
        .finish(&started.message)
        .ok()
        .map(|(_, message)| Proof {
            login_id: started.login_id,
            message,
        }))
}

fn finish(
    svc: &AuthVaultService,
    proof: &Proof,
    now_ms: u64,
) -> Result<FinishedLogin, AuthVaultError> {
    svc.finish_login(&proof.login_id, &proof.message, now_ms)
}

const WITH_PASSWORD: (CredentialKind, &str) = (CredentialKind::Password, PASSWORD);
const WRONG: (CredentialKind, &str) = (CredentialKind::Password, "WrongPass#907");

#[test]
fn login_is_single_use_expires_and_needs_the_password() {
    let svc = AuthVaultService::new();
    let tenant = TenantId::new_v7();
    let (_, user_id) = register(&svc, tenant, "anna");
    assert!(begin(&svc, tenant, "anna", WRONG, NOW).unwrap().is_none());
    // Неизвестный пользователь получает ответ, неотличимый от неверного пароля
    let ghost = begin(&svc, tenant, "ghost", WITH_PASSWORD, NOW).unwrap();
    assert!(ghost.is_none());

    let proof = begin(&svc, tenant, "anna", WITH_PASSWORD, NOW)
        .unwrap()
        .unwrap();
    let done = finish(&svc, &proof, NOW + 1).unwrap();
    assert_eq!((done.user_id, done.username.as_str()), (user_id, "anna"));
    let gone = Some(AuthVaultError::LoginNotFound);
    assert_eq!(finish(&svc, &proof, NOW + 2).err(), gone, "повтор");

    let late = begin(&svc, tenant, "anna", WITH_PASSWORD, NOW)
        .unwrap()
        .unwrap();
    assert_eq!(finish(&svc, &late, NOW + LOGIN_TTL_MS).err(), gone);
    let mut broken = begin(&svc, tenant, "anna", WITH_PASSWORD, NOW)
        .unwrap()
        .unwrap();
    broken.message[0] ^= 1;
    assert_eq!(
        finish(&svc, &broken, NOW).err(),
        Some(AuthVaultError::InvalidCredentials)
    );
}

#[test]
fn guessing_locks_only_the_attacked_credential() {
    let svc = AuthVaultService::new();
    let tenant = TenantId::new_v7();
    register(&svc, tenant, "anna");
    register(&svc, tenant, "boris");
    for _ in 0..MAX_FAILED_LOGIN_ATTEMPTS {
        assert!(begin(&svc, tenant, "anna", WRONG, NOW).unwrap().is_none());
    }
    assert!(matches!(
        begin(&svc, tenant, "anna", WITH_PASSWORD, NOW).err(),
        Some(AuthVaultError::AccountTemporarilyLocked { .. })
    ));
    // Перебор закрывает пароль, но не ключ восстановления
    let recovery = (CredentialKind::RecoveryKey, RECOVERY);
    for _ in 0..3 * MAX_FAILED_LOGIN_ATTEMPTS {
        let guess = (CredentialKind::RecoveryKey, "CX-AAAA-BBBB-CCCC-DDDD");
        assert!(begin(&svc, tenant, "anna", guess, NOW).unwrap().is_none());
    }
    let proof = begin(&svc, tenant, "anna", recovery, NOW).unwrap().unwrap();
    assert!(finish(&svc, &proof, NOW).is_ok());
    assert!(begin(&svc, tenant, "boris", WITH_PASSWORD, NOW).is_ok());

    let later = NOW + FIRST_LOCKOUT_MS + 1;
    svc.prune_expired(later);
    let proof = begin(&svc, tenant, "anna", WITH_PASSWORD, later)
        .unwrap()
        .unwrap();
    assert!(finish(&svc, &proof, later).is_ok());
}

#[test]
fn the_server_secret_and_a_new_password_survive_a_restart() {
    let svc = AuthVaultService::new();
    let tenant = TenantId::new_v7();
    let (keys, _) = register(&svc, tenant, "anna");
    let new = (CredentialKind::Password, "OtherPass#806");
    let record = enroll(&svc, &keys, new.0, new.1);
    assert!(AuthVaultService::validate_record(&record).is_ok());
    assert!(AuthVaultService::validate_record(b"junk").is_err());
    let recovery = (CredentialKind::RecoveryKey, "CX-NEW1-NEW2-NEW3-NEW4");
    let recovery_record = enroll(&svc, &keys, recovery.0, recovery.1);
    svc.replace_credentials(tenant, "anna", &record, &recovery_record)
        .unwrap();
    assert!(
        begin(&svc, tenant, "anna", WITH_PASSWORD, NOW)
            .unwrap()
            .is_none()
    );

    let restarted = AuthVaultService::new();
    assert!(restarted.restore_opaque_setup(b"junk").is_err());
    restarted
        .restore_opaque_setup(&svc.export_opaque_setup())
        .unwrap();
    restarted
        .register_user(&RegisterUserRequest {
            public_key_bundle: Some(keys.public().clone()),
            password_record: record,
            recovery_record,
        })
        .unwrap();
    for secret in [new, recovery] {
        let proof = begin(&restarted, tenant, "anna", secret, NOW)
            .unwrap()
            .unwrap();
        assert!(finish(&restarted, &proof, NOW).is_ok());
    }
}

#[test]
fn keys_signed_by_someone_else_are_not_registered() {
    let svc = AuthVaultService::new();
    let keys = AccountKeys::generate(TenantId::new_v7(), "anna", NOW).unwrap();
    let record = enroll(&svc, &keys, CredentialKind::Password, PASSWORD);
    let mut forged = keys.public().clone();
    forged.username = "boris".to_string();
    let result = svc.register_user(&RegisterUserRequest {
        public_key_bundle: Some(forged),
        password_record: record.clone(),
        recovery_record: record,
    });
    assert!(matches!(result, Err(AuthVaultError::Keys(_))));
}

#[test]
fn tokens_are_verified_while_the_service_is_down() {
    let svc = AuthVaultService::new();
    let verifier = svc.export_autonomous_verifier();
    let tenant = TenantId::new_v7();
    let (_, anna) = register(&svc, tenant, "anna");
    let (_, boris) = register(&svc, tenant, "boris");
    let mint = |user| {
        svc.mint_session_token(tenant, user, DeviceId::new_v7(), NOW)
            .unwrap()
    };
    let (anna_token, boris_token) = (mint(anna), mint(boris));

    svc.set_simulated_outage(true);
    assert_eq!(
        begin(&svc, tenant, "anna", WITH_PASSWORD, NOW).err(),
        Some(AuthVaultError::ServiceUnavailable)
    );
    let claims = verifier.verify_token(&anna_token, NOW + 1).unwrap();
    assert_eq!((claims.user_id, claims.tenant_id), (anna, tenant));
    assert!(verifier.verify_token(&boris_token, NOW + 1).is_ok());
    verifier.revoke_user(tenant, boris);
    assert_eq!(
        verifier.verify_token(&boris_token, NOW + 2).err(),
        Some(AuthVaultError::SessionRevoked)
    );
    assert!(verifier.verify_token(&anna_token, NOW + 2).is_ok());
}

#[test]
fn a_token_dies_on_time_and_can_be_revoked_even_when_it_is_cached() {
    let svc = AuthVaultService::new();
    let verifier = svc.export_autonomous_verifier();
    let tenant = TenantId::new_v7();
    let (_, anna) = register(&svc, tenant, "anna");
    let mint = || {
        svc.mint_session_token(tenant, anna, DeviceId::new_v7(), NOW)
            .unwrap()
    };
    let (first, second) = (mint(), mint());
    let claims = verifier.verify_token(&first, NOW).unwrap();
    // Второй раз ответ берется из памяти, но срок и отзыв все равно проверяются
    assert!(
        verifier
            .verify_token(&first, claims.expires_at_ms - 1)
            .is_ok()
    );
    let expired = verifier.verify_token(&first, claims.expires_at_ms);
    assert_eq!(expired.err(), Some(AuthVaultError::TokenExpired));
    verifier.revoke_token(claims.token_id);
    let revoked = verifier.verify_token(&first, NOW);
    assert_eq!(revoked.err(), Some(AuthVaultError::SessionRevoked));
    assert!(
        verifier.verify_token(&second, NOW).is_ok(),
        "другое устройство работает"
    );

    let mut cut = second.clone();
    cut.ed25519_signature.pop();
    let mut nameless = second;
    nameless.user_id.pop();
    for bad in [cut, nameless] {
        assert!(verifier.verify_token(&bad, NOW).is_err());
    }
    let stranger = AuthVaultService::new().export_autonomous_verifier();
    assert!(
        stranger.verify_token(&mint(), NOW).is_err(),
        "токен чужого сервера"
    );
}

/// Один аккаунт на все прогоны: установка пароля намеренно медленная.
static ISSUED: LazyLock<(AuthVaultService, SignedSessionToken)> = LazyLock::new(|| {
    let svc = AuthVaultService::new();
    let tenant = TenantId::new_v7();
    let (_, user) = register(&svc, tenant, "prop_user");
    let token = svc
        .mint_session_token(tenant, user, DeviceId::new_v7(), NOW)
        .unwrap();
    (svc, token)
});

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn any_token_tampering_is_rejected(
        flip_idx in 0..64_usize,
        flip_mask in 1..=255_u8,
        time_extension_ms in 1..1_000_000_u64,
    ) {
        let (svc, token) = &*ISSUED;
        let verifier = svc.export_autonomous_verifier();
        prop_assert!(verifier.verify_token(token, NOW + 10).is_ok());
        let rejected = Some(AuthVaultError::InvalidCredentials);

        let mut longer = token.clone();
        longer.expires_at_ms += time_extension_ms;
        prop_assert_eq!(verifier.verify_token(&longer, NOW + 10).err(), rejected);

        let mut forged = token.clone();
        forged.ed25519_signature[flip_idx] ^= flip_mask;
        let rejected = Some(AuthVaultError::InvalidCredentials);
        prop_assert_eq!(verifier.verify_token(&forged, NOW + 10).err(), rejected);
    }
}

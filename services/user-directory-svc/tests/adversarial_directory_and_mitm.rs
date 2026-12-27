//! Поиск людей, изоляция организаций и попытки подменить ключи в каталоге.

#![allow(clippy::expect_used, clippy::unwrap_used)]

use auth_vault_svc::AuthVaultService;
use cryptox_e2ee::{
    AccountKeys, E2eeError, KeyChain, NewMessage, create_chat_key, open_chat_key, open_message,
    password::Enrollment, seal_message,
};
use cryptox_proto::{
    CredentialKind, DeviceId, PublicKeyChainProto, RegisterUserRequest, SignedSessionToken,
    TenantId, UserId,
};
use std::sync::OnceLock;
use user_directory_svc::{DirectoryError, UserDirectoryService};

const NOW: u64 = 1_790_000_000_000;

struct Member {
    keys: AccountKeys,
    id: UserId,
    token: SignedSessionToken,
}

/// Запись входа одна на всех: каталогу важны токены, а не пароль.
fn shared_record() -> Vec<u8> {
    static RECORD: OnceLock<Vec<u8>> = OnceLock::new();
    RECORD
        .get_or_init(|| {
            let kind = CredentialKind::Password;
            let (enrollment, request) = Enrollment::start(kind, "StrongPass#907").unwrap();
            let reply = AuthVaultService::new()
                .start_enrollment("shared", kind, &request)
                .unwrap();
            let keys = AccountKeys::generate(TenantId::new_v7(), "shared", NOW).unwrap();
            enrollment.finish(&keys, &reply).unwrap().record
        })
        .clone()
}

fn services() -> (AuthVaultService, UserDirectoryService) {
    let auth = AuthVaultService::new();
    let directory = UserDirectoryService::new(auth.export_autonomous_verifier());
    (auth, directory)
}

fn onboard(
    (auth, directory): &(AuthVaultService, UserDirectoryService),
    tenant: TenantId,
    username: &str,
) -> Member {
    let keys = AccountKeys::generate(tenant, username, NOW).unwrap();
    let (_, id) = auth
        .register_user(&RegisterUserRequest {
            public_key_bundle: Some(keys.public().clone()),
            password_record: shared_record(),
            recovery_record: shared_record(),
        })
        .unwrap();
    let token = auth
        .mint_session_token(tenant, id, DeviceId::new_v7(), NOW)
        .unwrap();
    directory
        .publish_or_rotate_entry(&token, username, username, keys.public().clone(), NOW)
        .unwrap();
    Member { keys, id, token }
}

#[test]
fn a_new_name_is_seen_by_name_and_by_id() {
    let services = services();
    let tenant = TenantId::new_v7();
    let anna = onboard(&services, tenant, "anna");
    let (_, directory) = &services;
    directory
        .rename_entry(tenant, anna.id, " Анна Петрова ")
        .unwrap();
    let by_id = directory.get_by_user_id(&anna.token, anna.id, NOW).unwrap();
    let by_name = directory.get_by_username(&anna.token, "anna", NOW).unwrap();
    assert_eq!(by_id.display_name, "Анна Петрова");
    assert_eq!(by_id, by_name);
    // Ключи прежние, а чужую организацию переименование не задевает
    assert_eq!(by_id.public_key_bundle.as_ref(), Some(anna.keys.public()));
    let elsewhere = directory.rename_entry(TenantId::new_v7(), anna.id, "x");
    assert_eq!(elsewhere, Err(DirectoryError::UserNotFound));
}

#[test]
fn people_are_found_by_prefix_and_can_start_an_encrypted_chat() {
    let services = services();
    let tenant = TenantId::new_v7();
    let anna = onboard(&services, tenant, "anna");
    let boris = onboard(&services, tenant, "boris");
    onboard(&services, tenant, "borislav");
    let (auth, directory) = &services;

    // Сервис входа недоступен, поиск от него не зависит
    auth.set_simulated_outage(true);
    let found = directory
        .search_by_prefix(&anna.token, "@bor", 10, NOW)
        .unwrap();
    let names: Vec<_> = found.entries.iter().map(|e| e.username.as_str()).collect();
    assert_eq!(names, ["boris", "borislav"]);
    let to_boris = found.entries[0].public_key_bundle.as_ref().unwrap();
    let entry = directory
        .get_by_user_id(&boris.token, anna.id, NOW)
        .unwrap();
    let to_anna = entry.public_key_bundle.as_ref().unwrap();

    directory.set_simulated_outage(true);
    assert_eq!(
        directory.get_by_username(&anna.token, "@boris", NOW).err(),
        Some(DirectoryError::ServiceUnavailable)
    );
    let (record, key) = create_chat_key(&anna.keys, to_boris, 1, NOW).unwrap();
    let message = NewMessage {
        payload: "нашла тебя".as_bytes(),
        media_ids: Vec::new(),
    };
    let envelope = seal_message(&anna.keys, &key, message, None, NOW).unwrap();
    let to_anna = KeyChain::verify(&PublicKeyChainProto {
        versions: vec![to_anna.clone()],
    });
    let key = open_chat_key(&boris.keys, &to_anna.unwrap(), &record).unwrap();
    let read = open_message(&key, &envelope).unwrap();
    assert_eq!(read, "нашла тебя".as_bytes());
}

#[test]
fn another_organization_is_invisible() {
    let services = services();
    let ceo = onboard(&services, TenantId::new_v7(), "ceo_bank");
    let spy = onboard(&services, TenantId::new_v7(), "spy");
    let directory = &services.1;
    let found = directory.search_by_prefix(&spy.token, "@ceo", 50, NOW);
    assert!(found.unwrap().entries.is_empty());
    let missing = Some(DirectoryError::UserNotFound);
    let by_name = directory.get_by_username(&spy.token, "@ceo_bank", NOW);
    assert_eq!(by_name.err(), missing);
    let by_id = directory.get_by_user_id(&spy.token, ceo.id, NOW);
    assert_eq!(by_id.err(), missing);
}

#[test]
fn keys_cannot_be_replaced_or_rolled_back() {
    let services = services();
    let tenant = TenantId::new_v7();
    let anna = onboard(&services, tenant, "anna");
    let mallory = onboard(&services, tenant, "mallory");
    let publish = |token, bundle| {
        services
            .1
            .publish_or_rotate_entry(token, "anna", "Anna", bundle, NOW)
            .err()
    };
    let current = anna.keys.public().clone();
    assert_eq!(
        publish(&anna.token, current.clone()),
        Some(DirectoryError::KeyVersionRollback {
            current: 1,
            attempted: 1
        })
    );
    let mut swapped = current;
    swapped.key_version = 2;
    swapped.sealing_public_key[0] ^= 1;
    assert_eq!(
        publish(&anna.token, swapped),
        Some(DirectoryError::Crypto(E2eeError::UntrustedKeys))
    );
    // Ключи, подписанные кем-то другим
    assert!(publish(&anna.token, mallory.keys.public().clone()).is_some());
    assert!(publish(&mallory.token, anna.keys.public().clone()).is_some());
    let entry = services.1.get_by_user_id(&mallory.token, anna.id, NOW);
    let bundle = entry.unwrap().public_key_bundle.clone();
    assert_eq!(bundle.as_ref(), Some(anna.keys.public()));
}

#[test]
fn names_are_checked_and_the_directory_can_be_down() {
    let services = services();
    let anna = onboard(&services, TenantId::new_v7(), "anna");
    let directory = &services.1;
    let invalid = Some(DirectoryError::InvalidUsername);
    for name in ["ab", "анна", "an na", "an-na", &"a".repeat(33)] {
        assert_eq!(
            directory.get_by_username(&anna.token, name, NOW).err(),
            invalid
        );
    }
    for prefix in ["", "@", "ан", "a%", &"a".repeat(33)] {
        assert_eq!(
            directory
                .search_by_prefix(&anna.token, prefix, 5, NOW)
                .err(),
            invalid
        );
    }
    assert!(
        directory
            .get_by_username(&anna.token, " @ANNA ", NOW)
            .is_ok()
    );

    directory.set_simulated_outage(true);
    let down = Some(DirectoryError::ServiceUnavailable);
    assert_eq!(
        directory.get_by_username(&anna.token, "anna", NOW).err(),
        down
    );
    assert_eq!(
        directory.get_by_user_id(&anna.token, anna.id, NOW).err(),
        down
    );
    assert_eq!(
        directory.search_by_prefix(&anna.token, "an", 5, NOW).err(),
        down
    );
    directory.set_simulated_outage(false);
    assert!(directory.get_by_username(&anna.token, "anna", NOW).is_ok());
}

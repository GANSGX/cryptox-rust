use super::{NOW, NOW_MS, person, tenant};
use crate::{
    Account,
    auth::{Credential, CredentialSetup, LoginFlow, create_account, generate_recovery_key},
    new_media_key, open_media_chunk, seal_media_chunk,
};
use auth_vault_svc::{AuthVaultService, LoginAttempt};
use cryptox_proto::{CredentialKind, PublicKeyBundle, RegisterUserRequest};
use prost::Message;

const PASSWORD: &str = "StrongPass#907";

fn enroll(
    server: &AuthVaultService,
    keys: &Account,
    secret: &str,
    is_recovery: bool,
) -> Credential {
    let kind = if is_recovery {
        CredentialKind::RecoveryKey
    } else {
        CredentialKind::Password
    };
    let mut setup = CredentialSetup::new(secret, is_recovery).unwrap();
    let reply = server
        .start_enrollment(&keys.username(), kind, &setup.message())
        .unwrap();
    let done = setup.finish(keys, &reply).unwrap();
    assert!(setup.finish(keys, &reply).is_err(), "шаг одноразовый");
    done
}

fn login(
    server: &AuthVaultService,
    secret: &str,
    kind: CredentialKind,
) -> Result<LoginFlow, String> {
    let mut flow = LoginFlow::new(secret, kind == CredentialKind::RecoveryKey)?;
    let started = server
        .start_login(
            &LoginAttempt {
                tenant_id: tenant(),
                username: "anna",
                kind,
                message: &flow.message(),
                device: None,
            },
            NOW_MS,
        )
        .unwrap();
    let proof = flow.prove(&started.message)?;
    server
        .finish_login(&started.login_id, &proof, NOW_MS)
        .unwrap();
    assert!(flow.prove(&started.message).is_err(), "шаг одноразовый");
    Ok(flow)
}

#[test]
fn password_and_recovery_key_open_the_same_account() {
    let server = AuthVaultService::new();
    let anna = person("anna");
    let recovery_key = generate_recovery_key();
    let password = enroll(&server, &anna, PASSWORD, false);
    let recovery = enroll(&server, &anna, &recovery_key, true);
    server
        .register_user(&RegisterUserRequest {
            public_key_bundle: Some(PublicKeyBundle::decode(&*anna.public_keys()).unwrap()),
            password_record: password.record,
            recovery_record: recovery.record,
        })
        .unwrap();

    let open = |flow: &LoginFlow, vault: &[u8]| {
        flow.open_account(&anna.key_chain(), &anna.previous_masters(), vault)
    };
    for (secret, kind, vault) in [
        (PASSWORD, CredentialKind::Password, &password.vault),
        (&recovery_key, CredentialKind::RecoveryKey, &recovery.vault),
    ] {
        let flow = login(&server, secret, kind).unwrap();
        assert_eq!(
            open(&flow, vault).unwrap().master_secret(),
            anna.master_secret()
        );
        assert!(open(&flow, b"junk").is_err());
    }
    assert!(login(&server, "WrongPass#907", CredentialKind::Password).is_err());
    let unproven = LoginFlow::new(PASSWORD, false).unwrap();
    assert!(open(&unproven, &password.vault).is_err());
}

#[test]
fn a_device_restores_the_account_after_the_keys_change() {
    let first = person("anna");
    assert!(first.last_previous_master().is_none());
    let second = first.rotate().unwrap();
    assert!(second.last_previous_master().is_some());
    assert_ne!(first.public_keys(), second.public_keys());
    assert!(second.first_private_version() > first.first_private_version());

    let restore =
        |secret: &[u8]| Account::restore(secret, &second.key_chain(), &second.previous_masters());
    let opened = restore(&second.master_secret()).unwrap();
    assert_eq!(opened.public_keys(), second.public_keys());
    assert!(restore(&first.master_secret()).is_err());
    assert!(Account::restore(&second.master_secret(), b"junk", &[]).is_err());
    assert!(Account::restore(&second.master_secret(), &second.key_chain(), b"junk").is_err());
    assert!(create_account(b"short", "anna", NOW).is_err());
}

#[test]
fn private_data_opens_only_for_the_owner() {
    let anna = person("anna");
    let version = anna.first_private_version();
    let sealed = anna.seal_private_data(version, b"contacts").unwrap();
    let opened = anna.open_private_data(&sealed).unwrap();
    assert_eq!(
        (opened.version, opened.data),
        (version, b"contacts".to_vec())
    );
    assert!(person("boris").open_private_data(&sealed).is_err());
    assert!(anna.open_private_data(b"junk").is_err());
}

#[test]
fn a_file_part_opens_only_in_its_own_place() {
    let (key, media) = (new_media_key(), [3; 16]);
    let sealed = seal_media_chunk(&key, &media, 0, b"photo").unwrap();
    assert_eq!(
        open_media_chunk(&key, &media, 0, &sealed).unwrap(),
        b"photo"
    );
    assert!(open_media_chunk(&key, &media, 1, &sealed).is_err());
    assert!(open_media_chunk(&key, &[4; 16], 0, &sealed).is_err());
    assert!(open_media_chunk(&new_media_key(), &media, 0, &sealed).is_err());
    assert!(seal_media_chunk(&key, &[3; 15], 0, b"photo").is_err());
}

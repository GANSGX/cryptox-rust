//! Вход по паролю и ключу восстановления: сервер не узнает ни то, ни другое.

#![allow(clippy::unwrap_used)]

use cryptox_e2ee::{
    AccountKeys, E2eeError,
    password::{
        EnrolledCredential, Enrollment, LOGIN_CONTEXT, Login, OpaqueSuite, credential_id,
        new_recovery_key,
    },
};
use cryptox_proto::{CredentialKind, TenantId};
use opaque_ke::{
    CredentialFinalization, CredentialRequest, Identifiers, RegistrationRequest,
    RegistrationUpload, ServerLogin, ServerLoginParameters, ServerRegistration, ServerSetup,
};
use rand_core::OsRng;
use std::collections::BTreeSet;

type Setup = ServerSetup<OpaqueSuite>;

fn params<'a>() -> ServerLoginParameters<'a, 'a> {
    ServerLoginParameters {
        context: Some(LOGIN_CONTEXT),
        identifiers: Identifiers::default(),
    }
}

fn enroll(
    setup: &Setup,
    account: &AccountKeys,
    kind: CredentialKind,
    secret: &str,
) -> (EnrolledCredential, Vec<u8>) {
    let (enrollment, request) = Enrollment::start(kind, secret).unwrap();
    let reply = ServerRegistration::<OpaqueSuite>::start(
        setup,
        RegistrationRequest::deserialize(&request).unwrap(),
        &credential_id(kind, "anna"),
    )
    .unwrap();
    let done = enrollment
        .finish(account, &reply.message.serialize())
        .unwrap();
    let upload = RegistrationUpload::<OpaqueSuite>::deserialize(&done.record).unwrap();
    let stored = ServerRegistration::finish(upload).serialize().to_vec();
    (done, stored)
}

fn login(
    setup: &Setup,
    stored: &[u8],
    enrolled: &EnrolledCredential,
    account: &AccountKeys,
    kind: CredentialKind,
    secret: &str,
) -> Result<AccountKeys, E2eeError> {
    let (login, request) = Login::start(kind, secret)?;
    let started = ServerLogin::start(
        &mut OsRng,
        setup,
        Some(ServerRegistration::<OpaqueSuite>::deserialize(stored).unwrap()),
        CredentialRequest::deserialize(&request).unwrap(),
        &credential_id(kind, "anna"),
        params(),
    )
    .unwrap();
    let (unlocked, proof) = login.finish(&started.message.serialize())?;
    started
        .state
        .finish(
            CredentialFinalization::deserialize(&proof).unwrap(),
            params(),
        )
        .unwrap();
    unlocked.open_vault(account.chain(), account.previous_masters(), &enrolled.vault)
}

#[test]
fn password_and_recovery_key_open_the_same_account() {
    let setup = Setup::new(&mut OsRng);
    let account = AccountKeys::generate(TenantId::new_v7(), "anna", 1_790_000_000_000).unwrap();
    let recovery = new_recovery_key();
    let (by_password, password_file) =
        enroll(&setup, &account, CredentialKind::Password, "StrongPass#907");
    let (by_key, key_file) = enroll(&setup, &account, CredentialKind::RecoveryKey, &recovery);

    let enter = |secret: &str| {
        let kind = CredentialKind::Password;
        login(&setup, &password_file, &by_password, &account, kind, secret)
    };
    let opened = enter("StrongPass#907").unwrap();
    assert_eq!(opened.master_secret(), account.master_secret());
    assert_eq!(
        enter("StrongPass#908").err(),
        Some(E2eeError::WrongCredential)
    );

    // Регистр и пробелы в ключе восстановления не важны
    let typed = format!(" {} ", recovery.to_lowercase());
    let kind = CredentialKind::RecoveryKey;
    let opened = login(&setup, &key_file, &by_key, &account, kind, &typed).unwrap();
    assert_eq!(opened.master_secret(), account.master_secret());

    // Сейф одного способа входа другим не открыть
    assert!(login(&setup, &key_file, &by_password, &account, kind, &recovery).is_err());
}

#[test]
fn recovery_keys_are_readable_and_unique() {
    let keys: Vec<_> = (0..300).map(|_| new_recovery_key()).collect();
    let mut used = BTreeSet::new();
    for key in &keys {
        let groups: Vec<_> = key.split('-').collect();
        assert_eq!(groups[0], "CX");
        assert_eq!(groups.len(), 5);
        assert!(groups[1..].iter().all(|group| group.len() == 4), "{key}");
        used.extend(groups[1..].concat().chars());
    }
    assert_eq!(keys.iter().collect::<BTreeSet<_>>().len(), keys.len());
    // Встречаются все 32 знака, иначе ключ проще подобрать
    assert_eq!(used.len(), 32);
}

#[test]
fn each_person_and_way_to_sign_in_has_its_own_record() {
    let ids = [
        credential_id(CredentialKind::Password, "anna"),
        credential_id(CredentialKind::RecoveryKey, "anna"),
        credential_id(CredentialKind::Password, "boris"),
    ];
    assert_eq!(ids.iter().collect::<BTreeSet<_>>().len(), ids.len());
}

#[test]
fn a_new_password_is_latin_only() {
    let refused = |secret| Enrollment::start(CredentialKind::Password, secret).err();
    for secret in ["СинийКит#907", "kR7#vq2Lж", "kR7#vq2Lé", "kR7#vq2L\n"] {
        assert_eq!(
            refused(secret),
            Some(E2eeError::PasswordNotLatin),
            "{secret}"
        );
    }
    assert_eq!(refused("kR7# vq2L~"), None);
}

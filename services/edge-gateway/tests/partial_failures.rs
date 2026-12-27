//! Сбой посередине операции не оставляет занятых имен и потерянных данных.

#![allow(clippy::unwrap_used)]

mod common;

use common::{
    TestServer,
    accounts::{first_private_data, open_vault},
    device::PASSWORD,
    request, start, start_at,
};
use cryptox_proto::{
    ClientWireOp, ClientWireRequestProto, ClientWireResponseProto, CredentialKind,
};
use edge_gateway::state::GatewayState;
use prost::Message;

async fn listed(srv: &TestServer, user: &str) -> Vec<String> {
    let reply = srv
        .proto(request(ClientWireOp::SearchDirectory, user))
        .await;
    reply.peers.into_iter().map(|peer| peer.username).collect()
}

#[tokio::test]
async fn a_registration_that_failed_leaves_the_name_and_the_email_free() {
    let srv = start().await;
    let auth = srv.state.gateway.auth_service();
    let (_, prepared, _) = srv.prepare_register("anna", "anna@mail.ru").await.unwrap();
    auth.set_simulated_outage(true);
    let failed = srv.proto(prepared.clone()).await;
    assert!(!failed.ok);
    assert!(
        failed.error_message.contains("позже"),
        "{}",
        failed.error_message
    );
    assert!(srv.try_register("anna", "anna@mail.ru").await.is_err());
    auth.set_simulated_outage(false);
    // Те же данные принимаются, как только сервис ожил
    let done = srv.proto(prepared).await;
    assert!(done.ok, "{}", done.error_message);
    let taken = srv.try_register("vera", "anna@mail.ru").await.unwrap_err();
    assert!(taken.contains("почтой"), "{taken}");
}

#[tokio::test]
async fn an_account_prepared_for_another_server_is_refused() {
    let srv = start().await;
    let (_, request, _) = srv.prepare_register("anna", "anna@mail.ru").await.unwrap();
    let spoil = |change: &dyn Fn(&mut cryptox_proto::AuthRequestProto)| {
        let mut bad = request.clone();
        change(bad.auth.as_mut().unwrap());
        bad
    };
    for bad in [
        spoil(&|auth| auth.public_keys.as_mut().unwrap().tenant_id = vec![1; 16]),
        spoil(&|auth| auth.password_vault.as_mut().unwrap().nonce.clear()),
        spoil(&|auth| auth.recovery_vault.as_mut().unwrap().encrypted_payload = vec![0; 300]),
        spoil(&|auth| auth.opaque_message = b"junk".to_vec()),
        spoil(&|auth| auth.public_keys = None),
    ] {
        assert!(!srv.proto(bad).await.ok);
    }
    let done = srv.proto(request).await;
    assert!(done.ok, "отказы не заняли имя: {}", done.error_message);
}

#[tokio::test]
async fn people_stay_searchable_and_reachable_after_the_directory_returns() {
    let srv = start().await;
    srv.register("boris").await;
    srv.state
        .gateway
        .directory_service()
        .set_simulated_outage(true);
    // Без поиска зарегистрироваться можно, запись появится при следующем входе
    srv.register("anna").await;
    srv.state
        .gateway
        .directory_service()
        .set_simulated_outage(false);
    let find = || ClientWireRequestProto {
        search_query: "anna".to_string(),
        ..request(ClientWireOp::SearchDirectory, "boris")
    };
    assert!(srv.proto(find()).await.peers.is_empty());
    srv.login("anna", PASSWORD).await.unwrap();
    assert_eq!(srv.proto(find()).await.peers[0].username, "anna");
}

#[tokio::test]
async fn a_name_changed_during_an_outage_reaches_the_directory_after_the_next_login() {
    let srv = start().await;
    srv.register("anna").await;
    let anna = srv.state.account("anna").unwrap();
    let directory = srv.state.gateway.directory_service();
    let copy = || {
        let entry = directory.get_by_username(&anna.active_token(), "anna", GatewayState::now_ms());
        entry.unwrap().display_name.clone()
    };
    directory.set_simulated_outage(true);
    let renamed = srv.proto(ClientWireRequestProto {
        display_name: "Анна Петрова".to_string(),
        ..request(ClientWireOp::ChangeDisplayName, "anna")
    });
    assert!(renamed.await.ok);
    directory.set_simulated_outage(false);
    assert_ne!(copy(), "Анна Петрова");
    srv.login("anna", PASSWORD).await.unwrap();
    assert_eq!(copy(), "Анна Петрова");
}

#[tokio::test]
async fn chats_are_listed_from_the_newest_message() {
    let srv = start().await;
    for user in ["anna", "boris", "vera", "gleb"] {
        srv.register(user).await;
    }
    for peer in ["boris", "vera", "gleb"] {
        srv.send("anna", peer, "привет").await;
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    }
    assert_eq!(listed(&srv, "anna").await, ["gleb", "vera", "boris"]);
    srv.send("boris", "anna", "ответ").await;
    assert_eq!(listed(&srv, "anna").await, ["boris", "gleb", "vera"]);
}

#[tokio::test]
async fn junk_and_unknown_requests_get_a_clear_refusal() {
    let srv = start().await;
    srv.register("anna").await;
    let kind = "application/x-protobuf";
    let junk = srv
        .raw("POST", "/rpc/v1/client-wire", "", kind, b"\xff\xff")
        .await;
    let reply = ClientWireResponseProto::decode(junk.body.as_slice()).unwrap();
    assert!(!reply.ok && !reply.error_message.is_empty());
    let unknown = ClientWireRequestProto {
        op: 9_999,
        ..request(ClientWireOp::GetState, "anna")
    };
    assert!(!srv.proto(unknown).await.ok);
    assert!(srv.proto(request(ClientWireOp::GetState, "anna")).await.ok);
}

#[tokio::test]
async fn a_password_changed_during_an_outage_is_not_lost() {
    const NEW_PASSWORD: &str = "OtherPass#806";
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("test.redb");
    let srv = start_at(&db).await;
    let recovery_key = srv.register("anna").await;
    let kind = CredentialKind::RecoveryKey;
    let (unlocked, proof) = srv.prove("anna", kind, &recovery_key).await.unwrap();
    let done = srv
        .proto(ClientWireRequestProto {
            auth: Some(proof),
            ..request(ClientWireOp::FinishLogin, "anna")
        })
        .await;
    let keys = open_vault(&unlocked, &done).rotate().unwrap();
    let ticket = done.auth.unwrap().login_id;
    let reset = srv
        .prepare_reset("anna", &keys, &recovery_key, NEW_PASSWORD, ticket)
        .await
        .unwrap();

    // Сервис входа отключился перед самым последним шагом
    srv.state.gateway.auth_service().set_simulated_outage(true);
    let reply = srv
        .proto(ClientWireRequestProto {
            auth: Some(reset),
            private_data: Some(first_private_data(&keys)),
            ..request(ClientWireOp::FinishPasswordReset, "anna")
        })
        .await;
    assert!(reply.ok, "{}", reply.error_message);
    srv.state.gateway.auth_service().set_simulated_outage(false);
    // Украденный пароль не должен пережить сброс ни сейчас, ни после перезапуска
    assert!(srv.login("anna", PASSWORD).await.is_err());
    srv.login("anna", NEW_PASSWORD).await.unwrap();
    srv.stop().await;

    let srv = start_at(&db).await;
    assert!(srv.login("anna", PASSWORD).await.is_err());
    srv.login("anna", NEW_PASSWORD).await.unwrap();
}

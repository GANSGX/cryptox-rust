//! Сбоем считается только вина сервера. Иначе посторонний мусорными запросами нарисовал бы
//! аварию на публичной странице статуса.

#![allow(clippy::unwrap_used)]

mod common;

use common::{TestServer, request, start};
use cryptox_e2ee::first_private_version;
use cryptox_proto::{
    AuthRequestProto, ClientWireOp, ClientWireRequestProto, CredentialKind, EncryptedVaultBlob,
    KeyLogKnownProto,
};
use edge_gateway::hex::to_hex;

/// Виды операций, у которых есть сбои, и сколько их.
async fn failures(srv: &TestServer) -> Vec<String> {
    let metrics = srv.admin("GET", "/metrics", "").await.text();
    metrics
        .lines()
        .filter(|line| line.contains(r#"outcome="failed""#) && !line.ends_with(" 0"))
        .map(str::to_string)
        .collect()
}

fn blob(size: usize) -> EncryptedVaultBlob {
    EncryptedVaultBlob {
        tenant_id: vec![1; size],
        user_id: vec![2; size],
        vault_version: first_private_version(1),
        nonce: vec![3; size],
        encrypted_payload: vec![4; size],
    }
}

/// Испорченный запрос: `size` задает длину всех двоичных полей.
fn junk(op: ClientWireOp, caller: &str, size: usize) -> ClientWireRequestProto {
    let far = u64::MAX - size as u64;
    ClientWireRequestProto {
        peer_username: "boris".to_string(),
        auth: Some(AuthRequestProto {
            credential: CredentialKind::Password as i32,
            login_id: vec![5; size],
            opaque_message: vec![6; size],
            opaque_recovery_message: vec![7; size],
            password_vault: Some(blob(size)),
            recovery_vault: Some(blob(size)),
            previous_master: Some(blob(size)),
            ..AuthRequestProto::default()
        }),
        target_message_id: to_hex(&vec![8; size]),
        before_message_id: to_hex(&vec![9; size]),
        date_from_ms: far,
        date_to_ms: 1,
        limit: u32::MAX,
        media_id: to_hex(&vec![1; size]),
        chunk_index: u32::MAX,
        chunk_data: vec![2; size],
        private_data: Some(blob(size)),
        after_epoch: u32::MAX,
        known_log: Some(KeyLogKnownProto {
            sizes: vec![far, 0, 1],
            ..KeyLogKnownProto::default()
        }),
        peer_log_size: far,
        log_epoch: far,
        ..request(op, caller)
    }
}

#[tokio::test]
async fn junk_from_anyone_is_never_a_server_failure() {
    let srv = start().await;
    srv.register("anna").await;
    srv.register("boris").await;
    srv.send("anna", "boris", "привет").await;
    let mut asked = 0;
    for op in (0..100).filter_map(ClientWireOp::try_from_proto) {
        for size in [0, 1, 16, 32, 64] {
            let caller = if op.is_public() { "stranger" } else { "anna" };
            srv.proto(junk(op, caller, size)).await;
            // Мусор, который называет настоящий аккаунт
            srv.proto(junk(op, "anna", size)).await;
            asked += 1;
        }
    }
    assert!(asked > 100, "перебраны не все операции");
    assert_eq!(failures(&srv).await, Vec::<String>::new());
}

#[tokio::test]
async fn a_broken_sign_in_service_is_a_failure() {
    let srv = start().await;
    srv.register("anna").await;
    let (_, prepared, _) = srv.prepare_register("vera", "").await.unwrap();
    srv.state.gateway.auth_service().set_simulated_outage(true);
    for reply in [
        srv.try_register("gleb", "").await.unwrap_err(),
        srv.login("anna", common::device::PASSWORD)
            .await
            .unwrap_err(),
        srv.proto(prepared).await.error_message,
    ] {
        assert!(reply.contains("позже"), "{reply}");
    }
    let failed = failures(&srv).await.join("\n");
    for op in ["register_start", "login_start", "register_finish"] {
        assert!(failed.contains(op), "{op} не считается сбоем: {failed}");
    }
}

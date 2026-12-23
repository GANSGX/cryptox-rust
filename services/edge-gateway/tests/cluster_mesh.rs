//! Сервисы на разных TCP-портах: защита внутренней сети и автоматические предохранители.

#![allow(clippy::expect_used, clippy::unwrap_used)]

mod common;

use common::services::{Member, chat_key, new_gateway, onboard, seal};
use cryptox_e2ee::open_message;
use cryptox_proto::{ChannelId, TenantId};
use edge_gateway::{
    EdgeGateway,
    cluster_mesh::{
        CircuitState, DistributedRpcCluster, InternalRpcCommand, RpcMeshError,
        ZeroTrustClusterKeys, ZeroTrustRpcFrame,
    },
};
use std::{sync::Arc, time::Duration};
use tokio::{io::AsyncWriteExt, net::TcpStream};

const NOW: u64 = 1_790_000_000_000;

async fn cluster() -> (Arc<EdgeGateway>, Arc<DistributedRpcCluster>, Member, Member) {
    let gateway = new_gateway();
    let tenant = TenantId::new_v7();
    let anna = onboard(&gateway, tenant, "anna", NOW);
    let boris = onboard(&gateway, tenant, "boris", NOW);
    let cluster = DistributedRpcCluster::spawn_tcp_cluster_with_clock(Arc::clone(&gateway), || NOW)
        .await
        .unwrap();
    (gateway, cluster, anna, boris)
}

#[tokio::test]
async fn messages_travel_between_nodes_and_intruders_are_blocked() {
    let (gateway, cluster, anna, boris) = cluster().await;
    let token = anna.token.to_wire_bytes();
    let found = cluster
        .search_directory_over_tcp(&token, "@bor", 10, NOW)
        .await
        .unwrap();
    let bundle = found.entries[0].public_key_bundle.as_ref();
    assert_eq!(bundle, Some(boris.keys.public()));

    let key = chat_key(&anna, &boris, NOW);
    let envelope = seal(&anna, &key, "через сеть", NOW);
    let ack = cluster
        .route_message_over_tcp(&token, &envelope.to_wire_bytes(), NOW)
        .await
        .unwrap();
    assert!(!ack.was_deduplicated);
    let channel = ChannelId::from_slice(&envelope.channel_id).unwrap();
    let page = cluster
        .fetch_history_over_tcp(&boris.token.to_wire_bytes(), channel, None, 20, NOW)
        .await
        .unwrap();
    let read = open_message(&boris.keys, anna.keys.public(), &key, &page.envelopes[0]);
    assert_eq!(read.unwrap(), "через сеть".as_bytes());

    // Узел с чужим ключом
    let node = "messaging-svc";
    let command = InternalRpcCommand::PingHealth.to_protobuf_wire();
    let stranger = ZeroTrustClusterKeys::generate();
    let forged = ZeroTrustRpcFrame::seal_frame(&stranger, node, &command, NOW)
        .unwrap()
        .to_protobuf_wire();
    let mut stream = TcpStream::connect(cluster.messaging_node.listen_addr)
        .await
        .unwrap();
    stream
        .write_all(&(forged.len() as u32).to_be_bytes())
        .await
        .unwrap();
    stream.write_all(&forged).await.unwrap();
    for _ in 0..100 {
        if gateway.zero_trust_intrusions_blocked() > 0 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert_eq!(gateway.zero_trust_intrusions_blocked(), 1);

    // Повтор перехваченного пакета и пакет с чужим временем
    let frame = ZeroTrustRpcFrame::seal_frame(&cluster.keys, node, &command, NOW).unwrap();
    let seen = dashmap::DashMap::new();
    let open = |now, cache| frame.open_and_verify(&cluster.keys, node, now, cache);
    assert!(open(NOW, Some(&seen)).is_ok());
    let replay = Some(RpcMeshError::ReplayOrClockSkewDetected);
    assert_eq!(open(NOW, Some(&seen)).err(), replay);
    assert_eq!(open(NOW + 300_000, None).err(), replay);
}

#[tokio::test]
async fn breakers_open_on_failure_and_heal_themselves() {
    let (gateway, cluster, anna, boris) = cluster().await;
    let directory = gateway.directory_circuit_breaker();
    let presence = gateway.presence_circuit_breaker();
    directory.configure(2, 100);
    presence.configure(2, 100);
    let token = anna.token.to_wire_bytes();
    let search = |now| cluster.search_directory_over_tcp(&token, "@bor", 5, now);

    cluster.directory_node.set_node_alive(false);
    cluster.presence_node.set_node_alive(false);
    assert!(search(NOW).await.is_err());
    assert_eq!(directory.state(), CircuitState::Closed);
    assert!(search(NOW).await.is_err());
    assert_eq!(directory.state(), CircuitState::Open);
    assert_eq!(directory.trip_count(), 1);
    assert_eq!(
        search(NOW + 10).await.err(),
        Some(RpcMeshError::CircuitBreakerOpen("user-directory-svc"))
    );
    assert_eq!(directory.fast_rejected_count(), 1);

    // Сообщения ходят, пока оба узла лежат
    let key = chat_key(&anna, &boris, NOW);
    for n in 0..3 {
        let envelope = seal(&anna, &key, &format!("сообщение {n}"), NOW);
        let ack = cluster
            .route_message_over_tcp(&token, &envelope.to_wire_bytes(), NOW)
            .await
            .unwrap();
        assert!(!ack.was_deduplicated);
    }
    assert_eq!(presence.state(), CircuitState::Open);
    assert_eq!(gateway.absorbed_sidecar_failures(), 3);

    cluster.directory_node.set_node_alive(true);
    cluster.presence_node.set_node_alive(true);
    assert_eq!(search(NOW + 150).await.unwrap().entries.len(), 1);
    assert_eq!(directory.state(), CircuitState::Closed);
    assert_eq!(directory.auto_heal_count(), 1);

    let metrics = gateway.render_prometheus_metrics(None);
    assert!(
        metrics
            .contains("cryptox_circuit_breaker_auto_heals_total{service=\"user_directory_svc\"} 1")
    );
    assert!(metrics.contains("cryptox_absorbed_sidecar_failures_total 3"));
}

//! Сервисы на разных TCP-портах: защита внутренней сети и автоматические предохранители.

#![allow(clippy::expect_used, clippy::unwrap_used)]

mod common;

use common::services::{Member, chat_key, new_gateway, onboard, seal};
use cryptox_e2ee::open_message;
use cryptox_proto::{ChannelId, TenantId};
use edge_gateway::{
    EdgeGateway,
    cluster_mesh::{
        CircuitState, DistributedRpcCluster, InternalRpcCommand, InternalRpcResponse,
        MicroserviceTcpNode, RpcMeshError, ZeroTrustClusterKeys, ZeroTrustRpcFrame,
    },
};
use std::{sync::Arc, time::Duration};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
};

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
    let read = open_message(&key, &page.envelopes[0]);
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
async fn hostile_frames_are_counted_and_do_not_stop_the_node() {
    let (gateway, cluster, anna, _) = cluster().await;
    let node = "messaging-svc";
    let sealed = |command: &[u8]| {
        ZeroTrustRpcFrame::seal_frame(&cluster.keys, node, command, NOW)
            .unwrap()
            .to_protobuf_wire()
    };
    let send = async |size: u32, frame: &[u8]| {
        let mut stream = TcpStream::connect(cluster.messaging_node.listen_addr)
            .await
            .unwrap();
        stream.write_all(&size.to_be_bytes()).await.unwrap();
        // Узел вправе закрыть соединение, не дочитав
        let _ = stream.write_all(frame).await;
        let _ = stream.shutdown().await;
        let mut reply = Vec::new();
        let _ = stream.read_to_end(&mut reply).await;
        reply
    };
    let framed = async |frame: Vec<u8>| send(frame.len() as u32, &frame).await;
    assert!(framed(b"junk".to_vec()).await.is_empty());
    assert!(
        framed(sealed(b"junk")).await.is_empty(),
        "свой узел, но не команда"
    );
    assert_eq!(gateway.zero_trust_intrusions_blocked(), 2);
    // Обещание прислать 4 ГБ и обрыв посередине не занимают память и не считаются взломом
    assert!(send(u32::MAX, b"").await.is_empty());
    assert!(send(1_000, b"half").await.is_empty());
    assert_eq!(gateway.zero_trust_intrusions_blocked(), 2);
    let ping = InternalRpcCommand::PingHealth.to_protobuf_wire();
    assert!(!framed(sealed(&ping)).await.is_empty(), "узел жив");

    // Отказ самого сервиса доходит до вызвавшего как ошибка, а не как пустой ответ
    let refused = cluster
        .search_directory_over_tcp(b"junk", "@bor", 5, NOW)
        .await;
    assert!(matches!(refused, Err(RpcMeshError::RemoteServiceError(_))));
    let refused = cluster
        .route_message_over_tcp(&anna.token.to_wire_bytes(), b"junk", NOW)
        .await;
    assert!(matches!(refused, Err(RpcMeshError::RemoteServiceError(_))));
    let channel = ChannelId::from_slice(&[1; 16]).unwrap();
    let refused = cluster
        .fetch_history_over_tcp(b"junk", channel, None, 5, NOW)
        .await;
    assert!(matches!(refused, Err(RpcMeshError::RemoteServiceError(_))));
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

/// Узел, который на любой запрос отвечает одними и теми же байтами. `None`: молчит.
async fn broken_node(name: &'static str, reply: Option<Vec<u8>>) -> Arc<MicroserviceTcpNode> {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let listen_addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            let size = stream.read_u32().await.unwrap();
            let mut request = vec![0; size as usize];
            stream.read_exact(&mut request).await.unwrap();
            let Some(reply) = &reply else {
                std::future::pending::<()>().await;
                return;
            };
            stream.write_u32(reply.len() as u32).await.unwrap();
            stream.write_all(reply).await.unwrap();
        }
    });
    Arc::new(MicroserviceTcpNode {
        service_name: name,
        listen_addr,
        accept_connections: Arc::default(),
        intrusions_blocked: Arc::default(),
        requests_served: Arc::default(),
    })
}

#[tokio::test]
async fn wrong_and_missing_answers_of_a_node_are_errors_and_never_data() {
    let (gateway, cluster, anna, boris) = cluster().await;
    gateway.messaging_circuit_breaker().configure(100, 100);
    gateway.directory_circuit_breaker().configure(100, 100);
    let token = anna.token.to_wire_bytes();
    let envelope = seal(&anna, &chat_key(&anna, &boris, NOW), "привет", NOW);
    let channel = ChannelId::from_slice(&envelope.channel_id).unwrap();
    let sealed = |node, response: &InternalRpcResponse| {
        let response = response.to_protobuf_wire();
        let frame = ZeroTrustRpcFrame::seal_frame(&cluster.keys, node, &response, NOW);
        Some(frame.unwrap().to_protobuf_wire())
    };
    // Свой узел ответил не на тот вопрос, свой узел прислал мусор, ответ подменили, узел молчит
    let pong = |node| sealed(node, &InternalRpcResponse::Pong);
    let junk = |node| sealed(node, &InternalRpcResponse::OkBytes(vec![0xff]));
    let forged = |_| Some(b"\xff\xff".to_vec());
    let silent = |_| None;
    let answers: [&dyn Fn(&'static str) -> Option<Vec<u8>>; 4] = [&pong, &junk, &forged, &silent];
    for (case, answer) in answers.into_iter().enumerate() {
        let (messaging, directory) = ("messaging-svc", "user-directory-svc");
        let cluster = DistributedRpcCluster {
            keys: cluster.keys.clone(),
            gateway: Arc::clone(&gateway),
            messaging_node: broken_node(messaging, answer(messaging)).await,
            directory_node: broken_node(directory, answer(directory)).await,
            presence_node: Arc::clone(&cluster.presence_node),
            rpc_timeout: Duration::from_millis(500),
        };
        let wire = envelope.to_wire_bytes();
        let sent = cluster.route_message_over_tcp(&token, &wire, NOW).await;
        assert!(sent.is_err(), "ответ {case} принят за доставку");
        let found = cluster
            .search_directory_over_tcp(&token, "@bor", 5, NOW)
            .await;
        assert!(found.is_err(), "ответ {case} принят за список людей");
        let page = cluster
            .fetch_history_over_tcp(&token, channel, None, 5, NOW)
            .await;
        assert!(page.is_err(), "ответ {case} принят за историю");
    }
}

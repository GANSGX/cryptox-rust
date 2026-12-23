//! Передача данных сквозного шифрования: сервер хранит непрозрачные конверты и ничего не читает.

#![allow(clippy::expect_used, clippy::unwrap_used)]

mod common;

use common::{TestServer, options, request, start_with};
use cryptox_e2ee::Device;
use cryptox_proto::{
    ClientWireOp, ClientWireRequestProto, ClientWireResponseProto, SealedDeliveryProto,
};
use edge_gateway::state::StateOptions;
use std::path::Path;

async fn start(db: &Path) -> TestServer {
    start_with(StateOptions {
        e2ee_preview: true,
        ..options(Some(db), false)
    })
    .await
}

async fn publish(srv: &TestServer, device: &Device, one_time: usize) -> ClientWireResponseProto {
    let keys = device.create_key_packages(one_time, true).unwrap();
    srv.proto(ClientWireRequestProto {
        device_id: device.identity().device_id.to_vec(),
        key_packages: keys.one_time,
        last_resort_key_package: keys.last_resort.unwrap(),
        ..request(
            ClientWireOp::PublishKeyPackages,
            &device.identity().username,
        )
    })
    .await
}

/// Пустая публикация: только узнать, что уже лежит на сервере.
async fn status(srv: &TestServer, device: &Device) -> ClientWireResponseProto {
    srv.proto(ClientWireRequestProto {
        device_id: device.identity().device_id.to_vec(),
        ..request(
            ClientWireOp::PublishKeyPackages,
            &device.identity().username,
        )
    })
    .await
}

async fn claim(srv: &TestServer, caller: &str, peer: &str) -> ClientWireResponseProto {
    srv.proto(ClientWireRequestProto {
        peer_username: peer.to_string(),
        ..request(ClientWireOp::ClaimKeyPackages, caller)
    })
    .await
}

async fn send(srv: &TestServer, from: &str, to: &Device, payload: &[u8]) -> bool {
    srv.proto(ClientWireRequestProto {
        sealed_deliveries: vec![SealedDeliveryProto {
            recipient_username: to.identity().username.clone(),
            recipient_device_id: to.identity().device_id.to_vec(),
            payload: payload.to_vec(),
        }],
        ..request(ClientWireOp::SendSealed, from)
    })
    .await
    .ok
}

async fn fetch(srv: &TestServer, user: &str, device: &Device, ack: u64) -> Vec<(u64, Vec<u8>)> {
    let resp = srv
        .proto(ClientWireRequestProto {
            device_id: device.identity().device_id.to_vec(),
            acknowledged_sequence: ack,
            ..request(ClientWireOp::FetchSealed, user)
        })
        .await;
    assert!(resp.ok, "{}", resp.error_message);
    resp.sealed_items
        .into_iter()
        .map(|item| (item.sequence, item.payload))
        .collect()
}

async fn two_users(srv: &TestServer) -> (Device, Device) {
    for user in ["anna", "boris"] {
        srv.register(user).await;
    }
    (
        Device::create("anna", [1; 16]).unwrap(),
        Device::create("boris", [2; 16]).unwrap(),
    )
}

#[tokio::test]
async fn two_devices_talk_through_a_server_that_never_sees_the_text() {
    const TEXT: &str = "Совершенно секретно 4815162342";
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("sealed.redb");
    let srv = start(&db).await;
    let (anna, boris) = two_users(&srv).await;
    assert_eq!(publish(&srv, &boris, 2).await.key_packages_left, 2);

    let claimed = claim(&srv, "anna", "boris").await.device_key_packages;
    let chat = anna
        .start_chat("boris", &[claimed[0].key_package.clone()])
        .unwrap();
    let sealed = anna.encrypt(&chat.chat_id, TEXT.as_bytes()).unwrap();
    let mut socket = srv.ws_as("boris").await;
    assert!(send(&srv, "anna", &boris, &chat.welcome).await);
    assert!(send(&srv, "anna", &boris, &sealed).await);
    let events = socket.drain().await.0;
    assert_eq!(
        events.iter().filter(|e| e.event_type == "sealed").count(),
        2
    );
    drop(socket);

    // Перезапуск не теряет конверты
    srv.stop().await;
    let raw = std::fs::read(&db).unwrap();
    assert!(!raw.windows(TEXT.len()).any(|w| w == TEXT.as_bytes()));
    let srv = start(&db).await;
    assert!(srv.login("boris", common::PASSWORD).await.ok);
    let items = fetch(&srv, "boris", &boris, 0).await;
    let joined = boris.join_chat("anna", &items[0].1).unwrap();
    let got = boris.decrypt(&joined, &items[1].1).unwrap();
    assert_eq!(got.plaintext, TEXT.as_bytes());
    // Сервер раздает ровно то, что получил: открытого текста в конверте нет
    assert_eq!(items[1].1, sealed);
}

#[tokio::test]
async fn acknowledged_items_disappear_and_numbers_never_repeat() {
    let dir = tempfile::tempdir().unwrap();
    let srv = start(&dir.path().join("ack.redb")).await;
    let (_, boris) = two_users(&srv).await;
    publish(&srv, &boris, 0).await;
    for payload in [b"one", b"two"] {
        assert!(send(&srv, "anna", &boris, payload).await);
    }
    // Без подтверждения конверты выдаются снова
    for _ in 0..2 {
        let items = fetch(&srv, "boris", &boris, 0).await;
        assert_eq!(items, [(1, b"one".to_vec()), (2, b"two".to_vec())]);
    }
    assert_eq!(
        fetch(&srv, "boris", &boris, 1).await,
        [(2, b"two".to_vec())]
    );
    assert!(fetch(&srv, "boris", &boris, 2).await.is_empty());
    assert!(send(&srv, "anna", &boris, b"three").await);
    assert_eq!(
        fetch(&srv, "boris", &boris, 0).await,
        [(3, b"three".to_vec())]
    );
}

#[tokio::test]
async fn one_time_packages_are_given_once_and_the_reserve_stays() {
    let dir = tempfile::tempdir().unwrap();
    let srv = start(&dir.path().join("keys.redb")).await;
    let (_, boris) = two_users(&srv).await;
    assert!(!claim(&srv, "anna", "boris").await.ok, "устройств еще нет");
    assert!(!status(&srv, &boris).await.is_device_known);
    publish(&srv, &boris, 2).await;
    let laptop = Device::create("boris", [3; 16]).unwrap();
    publish(&srv, &laptop, 0).await;

    let known = status(&srv, &boris).await;
    assert!(known.is_device_known && known.key_packages_left == 2);
    assert_eq!(status(&srv, &laptop).await.key_packages_left, 0);

    let mut phone_keys = Vec::new();
    for _ in 0..4 {
        let claimed = claim(&srv, "anna", "boris").await.device_key_packages;
        assert_eq!(claimed.len(), 2, "по пакету на каждое устройство");
        phone_keys.push(claimed[0].key_package.clone());
    }
    assert_ne!(phone_keys[0], phone_keys[1]);
    assert_ne!(phone_keys[1], phone_keys[2]);
    assert_eq!(phone_keys[2], phone_keys[3], "дальше выдается запасной");
}

#[tokio::test]
async fn strangers_cannot_read_a_mailbox_or_abuse_the_transport() {
    let dir = tempfile::tempdir().unwrap();
    let srv = start(&dir.path().join("abuse.redb")).await;
    let (anna, boris) = two_users(&srv).await;
    publish(&srv, &boris, 0).await;
    assert!(send(&srv, "anna", &boris, b"for boris").await);

    // Чужой идентификатор устройства под своим именем открывает только собственный пустой ящик
    assert!(fetch(&srv, "anna", &boris, 0).await.is_empty());
    assert!(fetch(&srv, "anna", &boris, u64::MAX).await.is_empty());
    assert_eq!(fetch(&srv, "boris", &boris, 0).await.len(), 1);
    // Имя в запросе не заменяет сессию
    let forged = ClientWireRequestProto {
        device_id: boris.identity().device_id.to_vec(),
        ..request(ClientWireOp::FetchSealed, "boris")
    };
    let cookie = format!("Cookie: {}\r\n", srv.cookie_of("anna"));
    assert_eq!(srv.proto_with(&cookie, &forged).await.status(), 401);

    // Неизвестное устройство, пустой и слишком большой конверт
    assert!(!send(&srv, "boris", &anna, b"x").await);
    assert!(!send(&srv, "anna", &boris, b"").await);
    assert!(!send(&srv, "anna", &boris, &vec![0; 64 * 1024 + 1]).await);
    // Запас ключей и число устройств ограничены
    assert!(publish(&srv, &boris, 100).await.ok);
    assert!(!publish(&srv, &boris, 1).await.ok);
    for id in 10..25 {
        let extra = Device::create("boris", [id; 16]).unwrap();
        assert!(publish(&srv, &extra, 0).await.ok, "устройство {id}");
    }
    let extra = Device::create("boris", [99; 16]).unwrap();
    assert!(!publish(&srv, &extra, 0).await.ok);
}

#[tokio::test]
async fn the_transport_is_closed_unless_enabled() {
    let dir = tempfile::tempdir().unwrap();
    let srv = common::start(Some(&dir.path().join("off.redb")), false).await;
    let (_, boris) = two_users(&srv).await;
    assert!(!publish(&srv, &boris, 1).await.ok);
    assert!(!send(&srv, "anna", &boris, b"x").await);
}

//! Список устройств, их завершение, смена пароля и имени в настройках.

#![allow(clippy::expect_used, clippy::unwrap_used)]

mod common;

use common::{
    STORAGE_KEY, TestServer,
    device::{PASSWORD, to_peer},
    request, start, start_at,
};
use cryptox_proto::{ClientWireOp, ClientWireRequestProto, ClientWireResponseProto, DeviceProto};
use cryptox_storage::EncryptedStorageEngine;
use edge_gateway::state::tenant_id;
use std::path::Path;

const NEW_PASSWORD: &str = "OtherPass#806";
const DAY_MS: u64 = 24 * 60 * 60 * 1000;
const FIREFOX: &str =
    "User-Agent: Mozilla/5.0 (X11; Linux x86_64; rv:142.0) Gecko/20100101 Firefox/142.0\r\n";

/// Входит в аккаунт еще раз и возвращает cookie нового устройства. Прежнее остается текущим.
async fn enter_elsewhere(srv: &TestServer, user: &str, headers: &str) -> String {
    let reply = srv.login_reply(user, headers).await;
    reply.cookie().unwrap()
}

/// Выполняет запрос с устройства, у которого такая cookie.
async fn from_device(
    srv: &TestServer,
    cookie: &str,
    req: ClientWireRequestProto,
) -> ClientWireResponseProto {
    let own = srv.cookie_of(&req.caller_username);
    srv.keep_cookie(&req.caller_username, cookie);
    let user = req.caller_username.clone();
    let resp = srv.proto(req).await;
    srv.keep_cookie(&user, &own);
    resp
}

async fn devices(srv: &TestServer, cookie: &str) -> Vec<DeviceProto> {
    let resp = from_device(srv, cookie, request(ClientWireOp::ListDevices, "anna")).await;
    assert!(resp.ok, "{}", resp.error_message);
    resp.devices
}

fn end(id: &[u8]) -> ClientWireRequestProto {
    ClientWireRequestProto {
        device_id: id.to_vec(),
        ..request(ClientWireOp::EndDevice, "anna")
    }
}

async fn is_open(srv: &TestServer, cookie: &str) -> bool {
    let headers = format!("Cookie: {cookie}\r\n");
    let state = request(ClientWireOp::GetState, "anna");
    srv.proto_with(&headers, &state).await.status() == 200
}

/// Все входы становятся на сутки старше.
fn wait_a_day(db: &Path) {
    let tenant = tenant_id().unwrap();
    let engine = EncryptedStorageEngine::open_or_create(db, &STORAGE_KEY, 10).unwrap();
    let mut sessions = engine.load_all_sessions(tenant).unwrap();
    for (_, session) in &mut sessions {
        session.created_ms -= DAY_MS;
    }
    engine.put_sessions(tenant, &sessions).unwrap();
}

#[tokio::test]
async fn the_owner_sees_every_device_and_ends_a_stranger_at_once() {
    let srv = start().await;
    srv.register("anna").await;
    srv.register("boris").await;
    let owner = srv.cookie_of("anna");
    let thief = enter_elsewhere(&srv, "anna", FIREFOX).await;

    let list = devices(&srv, &owner).await;
    assert_eq!(list.len(), 2);
    assert!(list[0].is_current && !list[0].can_end);
    assert!(!list[1].is_current && list[1].can_end);
    assert_eq!(list[1].name, "Firefox 142, Linux");

    let mut own_socket = srv.ws_as("anna").await;
    let (_, mut thief_socket) = srv.ws(&format!("Cookie: {thief}\r\n")).await;
    let _ = (own_socket.drain().await, thief_socket.drain().await);
    // Чужой человек этого сделать не может, даже зная номер
    let foreign = ClientWireRequestProto {
        caller_username: "boris".to_string(),
        ..end(&list[1].id)
    };
    assert!(srv.proto(foreign).await.ok && is_open(&srv, &thief).await);

    assert!(srv.proto(end(&list[1].id)).await.ok);
    assert!(!is_open(&srv, &thief).await && is_open(&srv, &owner).await);
    let (events, _, is_closed) = thief_socket.drain().await;
    assert!(is_closed && events.is_empty(), "{events:?}");
    let (events, _, is_closed) = own_socket.drain().await;
    assert!(!is_closed && events.iter().any(|e| e.event_type == "devices_changed"));
    // Повторное нажатие ошибкой не считается, а себя так не завершить
    assert!(srv.proto(end(&list[1].id)).await.ok);
    assert!(!srv.proto(end(&list[0].id)).await.ok && is_open(&srv, &owner).await);
}

#[tokio::test]
async fn a_new_device_waits_a_day_before_it_can_push_others_out() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("devices.redb");
    let srv = start_at(&db).await;
    srv.register("anna").await;
    let owner = srv.cookie_of("anna");
    let thief = enter_elsewhere(&srv, "anna", "").await;
    let end_others = || request(ClientWireOp::EndOtherDevices, "anna");

    let list = from_device(&srv, &thief, request(ClientWireOp::ListDevices, "anna")).await;
    assert!(list.limited_until_ms > list.server_time_ms);
    let id = &list.devices[1].id;
    assert!(!list.devices[1].can_end);
    for attempt in [end(id), end_others()] {
        let refused = from_device(&srv, &thief, attempt).await;
        assert!(!refused.ok && refused.error_message.contains("сутки"));
    }
    srv.keep_cookie("anna", &thief);
    let change = srv.prepare_password_change("anna", PASSWORD, NEW_PASSWORD);
    assert!(change.await.unwrap_err().contains("сутки"));
    // Не помогает и запрос, начатый на другом устройстве
    srv.keep_cookie("anna", &owner);
    let change = srv.prepare_password_change("anna", PASSWORD, NEW_PASSWORD);
    let change = change.await.unwrap();
    let refused = from_device(&srv, &thief, change).await;
    assert!(refused.error_message.contains("сутки"));
    // Хозяин в это время может выгнать всех
    assert!(is_open(&srv, &owner).await);
    let third = enter_elsewhere(&srv, "anna", "").await;
    assert!(
        from_device(&srv, &thief, end_others())
            .await
            .error_message
            .contains("сутки")
    );
    assert!(from_device(&srv, &owner, end_others()).await.ok);
    assert!(!is_open(&srv, &thief).await && !is_open(&srv, &third).await);

    let phone = enter_elsewhere(&srv, "anna", "").await;
    srv.stop().await;
    wait_a_day(&db);
    let srv = start_at(&db).await;
    assert!(from_device(&srv, &phone, end_others()).await.ok);
    assert!(is_open(&srv, &phone).await && !is_open(&srv, &owner).await);
}

#[tokio::test]
async fn a_new_password_ends_other_devices_and_keeps_the_chats() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("password.redb");
    let srv = start_at(&db).await;
    let recovery_key = srv.register("anna").await;
    srv.register("boris").await;
    srv.send("anna", "boris", "до смены").await;
    let owner = srv.cookie_of("anna");
    let other = enter_elsewhere(&srv, "anna", "").await;

    let change = srv.prepare_password_change("anna", PASSWORD, NEW_PASSWORD);
    let change = change.await.unwrap();
    // Один и тот же ответ второй раз не принимается
    assert!(srv.proto(change.clone()).await.ok);
    assert!(!srv.proto(change).await.ok);
    assert!(is_open(&srv, &owner).await && !is_open(&srv, &other).await);
    srv.send("anna", "boris", "после смены").await;
    srv.stop().await;

    let srv = start_at(&db).await;
    assert!(srv.login("anna", PASSWORD).await.is_err());
    srv.login("anna", NEW_PASSWORD).await.unwrap();
    srv.login("boris", PASSWORD).await.unwrap();
    let texts = srv.history("anna", "boris").await;
    let texts: Vec<_> = texts.iter().map(|m| m.text.as_str()).collect();
    assert_eq!(texts, ["до смены", "после смены"]);
    // Прежний ключ восстановления подходит и дальше
    srv.recover("anna", &recovery_key, PASSWORD).await.unwrap();
    assert_eq!(srv.history("anna", "boris").await.len(), 2);
}

#[tokio::test]
async fn without_the_old_password_nothing_changes() {
    let srv = start().await;
    srv.register("anna").await;
    srv.register("mallory").await;
    let wrong = srv.prepare_password_change("anna", NEW_PASSWORD, "Third#805Pass");
    assert!(wrong.await.is_err());

    // Доказательство своего пароля не годится для чужого аккаунта
    let mut own = srv
        .prepare_password_change("mallory", PASSWORD, NEW_PASSWORD)
        .await
        .unwrap();
    let anna = srv.prepare_password_change("anna", PASSWORD, NEW_PASSWORD);
    let anna = anna.await.unwrap();
    own.caller_username = "anna".to_string();
    let vault = anna.auth.unwrap().password_vault;
    own.auth.as_mut().unwrap().password_vault = vault;
    let refused = srv.proto(own).await;
    assert!(!refused.ok && refused.error_message.contains("Старый пароль"));
    let known = srv.login_reply("anna", "").await.device_cookie().unwrap();

    // Подбор останавливается, но знакомым устройствам хозяина вход он не закрывает
    let mut errors = Vec::new();
    for _ in 0..12 {
        let guess = srv.prepare_password_change("anna", "Guess#806", NEW_PASSWORD);
        errors.push(guess.await.unwrap_err());
    }
    assert!(errors[11].contains("Слишком много"), "{errors:?}");
    assert!(srv.login("anna", PASSWORD).await.is_err());
    assert!(srv.may_start_login("anna", &known).await);
}

#[tokio::test]
async fn a_new_name_reaches_chats_search_and_the_disk() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("name.redb");
    let srv = start_at(&db).await;
    for user in ["anna", "boris", "stranger"] {
        srv.register(user).await;
    }
    srv.send("anna", "boris", "привет").await;
    let mut sockets = [srv.ws_as("boris").await, srv.ws_as("stranger").await];
    for socket in &mut sockets {
        let _ = socket.drain().await;
    }
    let rename = |name: &str| ClientWireRequestProto {
        display_name: name.to_string(),
        ..request(ClientWireOp::ChangeDisplayName, "anna")
    };
    assert!(!srv.proto(rename("Ан\u{202E}на")).await.ok);
    let renamed = srv.proto(rename(" Анна Петрова ")).await;
    assert!(renamed.ok && renamed.display_name == "Анна Петрова");
    // Повтор того же имени никого не беспокоит
    assert!(srv.proto(rename("Анна Петрова")).await.ok);

    let told = |events: Vec<cryptox_proto::ClientWireWsEventProto>| {
        let changed = events.iter().filter(|e| e.event_type == "profile_changed");
        changed.count()
    };
    let [boris, stranger] = &mut sockets;
    assert_eq!(told(boris.drain().await.0), 1);
    assert_eq!(told(stranger.drain().await.0), 0);
    drop(sockets);

    let (boris, stranger) = (srv.cookie_of("boris"), srv.cookie_of("stranger"));
    srv.stop().await;
    let srv = start_at(&db).await;
    srv.keep_cookie("boris", &boris);
    srv.keep_cookie("stranger", &stranger);
    for (user, query) in [("boris", ""), ("boris", "петрова"), ("stranger", "ann")] {
        let found = srv
            .proto(ClientWireRequestProto {
                search_query: query.to_string(),
                ..to_peer(ClientWireOp::SearchDirectory, user, "")
            })
            .await;
        assert_eq!(
            found.peers[0].display_name, "Анна Петрова",
            "{user}: {query}"
        );
    }
}

//! Подробности в списке устройств: откуда подключились, с какого браузера и телефона.

#![allow(clippy::expect_used, clippy::unwrap_used)]

mod common;

use common::{
    STORAGE_KEY, TestServer,
    city_base::{City, city_base},
    options, request, start_at, start_with,
};
use cryptox_proto::{ClientWireOp, ClientWireResponseProto, DeviceProto};
use cryptox_storage::EncryptedStorageEngine;
use edge_gateway::{config::ServerConfig, places::Places, state::tenant_id};
use prost::Message;
use std::path::Path;

const CHROME: &str = "User-Agent: Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/143.0.0.0 Safari/537.36\r\nSec-CH-UA-Platform-Version: \"19.0.0\"\r\n";
const PHONE: &str = "User-Agent: Mozilla/5.0 (Linux; Android 10; K) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/143.0.0.0 Mobile Safari/537.36\r\nSec-CH-UA-Platform-Version: \"16.0.0\"\r\nSec-CH-UA-Model: \"Pixel 9\"\r\n";

const CITIES: [City; 2] = [
    City {
        network: std::net::Ipv4Addr::new(203, 0, 113, 0),
        bits: 24,
        country: "RU",
        names: &[("en", "Novosibirsk"), ("ru", "Новосибирск")],
    },
    City {
        network: std::net::Ipv4Addr::new(198, 51, 100, 0),
        bits: 24,
        country: "NL",
        names: &[("en", "Amsterdam")],
    },
];

/// Базы из настроек сервера: города и одна сеть VPN внутри нидерландской.
fn places(dir: &Path) -> Places {
    let path = |name: &str| dir.join(name).to_str().unwrap().to_string();
    std::fs::write(path("cities"), city_base("DBIP-City-Lite", &CITIES)).unwrap();
    std::fs::write(path("vpn"), "198.51.100.0/25\n").unwrap();
    let config = ServerConfig::load(|name| match name {
        "CRYPTOX_DB_PATH" => Some(path("a.redb")),
        "CRYPTOX_CITY_DB" => Some(path("cities")),
        "CRYPTOX_VPN_LIST" => Some(path("vpn")),
        _ => None,
    });
    config.unwrap().options.places
}

fn from(address: &str) -> String {
    format!("X-Forwarded-For: {address}\r\n")
}

/// Список устройств глазами того, у кого такая cookie.
async fn list(srv: &TestServer, headers: &str) -> ClientWireResponseProto {
    let req = request(ClientWireOp::ListDevices, "anna");
    let reply = srv.proto_with(headers, &req).await;
    let resp = ClientWireResponseProto::decode(reply.body.as_slice()).unwrap();
    assert!(resp.ok, "{}", resp.error_message);
    resp
}

fn place(device: &DeviceProto) -> (&str, &str, bool) {
    (&device.country, &device.city, device.is_vpn)
}

#[tokio::test]
async fn the_list_tells_where_and_from_what_each_device_connects() {
    let dir = tempfile::tempdir().unwrap();
    let srv = start_with(|options| {
        options.trust_proxy = true;
        options.places = places(dir.path());
    })
    .await;
    srv.register("anna").await;
    let owner = format!("Cookie: {}\r\n", srv.cookie_of("anna"));
    let headers = format!("{PHONE}{}", from("198.51.100.200"));
    let reply = srv.login_reply("anna", &headers).await;
    let phone = format!("Cookie: {}\r\n", reply.cookie().unwrap());

    // Вход открыт без названия, оно появляется, как только устройство вернулось
    let resp = list(&srv, &format!("{owner}{CHROME}{}", from("203.0.113.24"))).await;
    assert_eq!(resp.place_source, "db-ip.com");
    let [own, other] = &resp.devices[..] else {
        panic!("устройств {}", resp.devices.len());
    };
    assert_eq!(own.name, "Chrome 143, Windows 11");
    assert_eq!(
        (own.address.as_str(), place(own)),
        ("203.0.113.24", ("RU", "Новосибирск", false))
    );
    assert_eq!(
        (other.name.as_str(), other.model.as_str()),
        ("Chrome 143, Android 16", "Pixel 9")
    );
    assert_eq!(place(other), ("NL", "Amsterdam", false));
    assert!(own.created_ms > 0 && own.created_ms <= other.created_ms);

    // Телефон включил VPN: город уже ничего не значит. Запрос без названия прежнее не стирает
    let headers = format!("{phone}{}", from("198.51.100.7"));
    let (status, _socket) = srv.ws(&headers).await;
    assert!(status.contains("101"), "{status}");
    let resp = list(&srv, &format!("{owner}{CHROME}{}", from("192.168.1.5"))).await;
    let [own, other] = &resp.devices[..] else {
        panic!("устройств {}", resp.devices.len());
    };
    assert_eq!(other.address, "198.51.100.7");
    assert_eq!(place(other), ("NL", "", true));
    assert_eq!(
        (other.name.as_str(), other.model.as_str()),
        ("Chrome 143, Android 16", "Pixel 9")
    );
    assert!(own.is_local && place(own) == ("", "", false));
}

#[tokio::test]
async fn an_old_login_gets_its_name_and_keeps_it_after_a_restart() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("old.redb");
    let srv = start_at(&db).await;
    srv.register("anna").await;
    let owner = format!("Cookie: {}\r\n", srv.cookie_of("anna"));
    let resp = list(&srv, &owner).await;
    assert_eq!(resp.devices[0].name, "");
    assert_eq!(
        (resp.devices[0].is_local, resp.place_source.as_str()),
        (true, "")
    );
    list(&srv, &format!("{owner}{CHROME}")).await;
    srv.state
        .purge_expired(edge_gateway::state::GatewayState::now_ms());
    srv.stop().await;

    let engine = EncryptedStorageEngine::open_or_create(&db, &STORAGE_KEY, 10).unwrap();
    let saved = engine.load_all_sessions(tenant_id().unwrap()).unwrap();
    drop(engine);
    assert_eq!(saved[0].1.device_name, "Chrome 143, Windows 11");
    assert_eq!(saved[0].1.last_address, "127.0.0.1");
    // Адрес человека не лежит на диске открытым текстом
    let raw = std::fs::read(&db).unwrap();
    assert!(!raw.windows(9).any(|bytes| bytes == b"127.0.0.1"));
}

#[tokio::test]
async fn broken_bases_leave_the_messenger_working_without_places() {
    let dir = tempfile::tempdir().unwrap();
    let broken = dir.path().join("broken");
    std::fs::write(&broken, "<html>404</html>").unwrap();
    for path in [broken.as_path(), &dir.path().join("missing")] {
        let mut options = options(&dir.path().join("a.redb"));
        options.places = Places::open(Some(path), Some(path));
        assert_eq!(options.places.source(), "");
        assert_eq!(options.places.find("203.0.113.24"), Default::default());
    }
    let maxmind = dir.path().join("maxmind");
    std::fs::write(&maxmind, city_base("GeoLite2-City", &CITIES)).unwrap();
    let places = Places::open(Some(&maxmind), None);
    assert_eq!(places.source(), "maxmind.com");
    assert_eq!(places.find("203.0.112.1"), Default::default());
}

#[tokio::test]
async fn the_page_asks_browsers_for_the_real_system() {
    let srv = start_with(|_| {}).await;
    let page = srv.raw("GET", "/", "", "text/plain", b"").await;
    let asked = "accept-ch: Sec-CH-UA-Platform-Version, Sec-CH-UA-Model";
    assert!(page.head.contains(asked), "{}", page.head);
}

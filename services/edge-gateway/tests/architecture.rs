//! Держит границы между частями сервера. Правила: docs/architecture/adr/0006-modular-monolith.md

#![allow(clippy::unwrap_used)]

use std::{collections::BTreeSet, process::Command};

/// Шифрование, журнал ключей и формат данных: работают и на сервере, и в браузере.
const CORE: [&str; 3] = ["cryptox-e2ee", "cryptox-keylog", "cryptox-proto"];
const SERVICES: [&str; 5] = [
    "auth-vault-svc",
    "user-directory-svc",
    "presence-receipts-svc",
    "messaging-svc",
    "key-log-svc",
];
/// `mio` это сетевая часть `tokio`. Сам `tokio` нужен библиотеке `akd` для таймеров и замков.
const NETWORK_AND_DISK: [&str; 6] = ["mio", "axum", "hyper", "reqwest", "redb", "cryptox-storage"];

/// Все библиотеки, от которых зависит пакет, вместе с чужими зависимостями.
fn dependencies(package: &str) -> BTreeSet<String> {
    let output = Command::new(env!("CARGO"))
        .args(["tree", "--locked", "--offline", "--edges", "normal"])
        .args(["--prefix", "none", "--package", package])
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()
        .unwrap();
    let error = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{package}: {error}");
    let names = String::from_utf8(output.stdout).unwrap();
    names
        .lines()
        .filter_map(|line| line.split(' ').next())
        .filter(|name| !name.is_empty() && *name != package)
        .map(ToString::to_string)
        .collect()
}

fn assert_independent(package: &str, forbidden: &[&str]) {
    let found = dependencies(package);
    let wrong: Vec<_> = forbidden.iter().filter(|f| found.contains(**f)).collect();
    assert!(
        wrong.is_empty(),
        "{package} не должен зависеть от {wrong:?}"
    );
}

#[test]
fn the_core_knows_nothing_about_the_network_the_disk_and_the_services() {
    for package in CORE {
        assert_independent(package, &NETWORK_AND_DISK);
        assert_independent(package, &SERVICES);
        assert_independent(package, &["edge-gateway"]);
    }
}

#[test]
fn only_the_gateway_brings_the_services_together() {
    for package in SERVICES {
        assert_independent(package, &["edge-gateway", "axum"]);
    }
    assert_independent("cryptox-storage", &SERVICES);
    // Внутренний токен проверяют все, поэтому пакет входа разрешён
    for package in [
        "user-directory-svc",
        "presence-receipts-svc",
        "messaging-svc",
    ] {
        assert_independent(
            package,
            &[
                "user-directory-svc",
                "presence-receipts-svc",
                "messaging-svc",
                "key-log-svc",
            ],
        );
    }
}

#[test]
fn only_the_key_log_writes_to_the_disk_besides_the_gateway() {
    for package in SERVICES.into_iter().filter(|name| *name != "key-log-svc") {
        assert_independent(package, &["redb", "cryptox-storage"]);
    }
    // Проверяет и саму проверку: разрешённая связь должна находиться
    assert!(dependencies("key-log-svc").contains("cryptox-storage"));
}

#[test]
fn observation_does_not_share_code_with_the_messenger() {
    assert_independent("watch-svc", &CORE);
    assert_independent("watch-svc", &SERVICES);
    assert_independent("watch-svc", &["edge-gateway", "cryptox-storage"]);
}

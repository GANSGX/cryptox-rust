//! Собранная программа наблюдения: запуск, остановка и объяснение ошибок в настройках.

#![allow(clippy::unwrap_used)]

use std::{
    io::{BufRead, BufReader, Read, Write},
    net::TcpStream,
    path::Path,
    process::{Child, Command, Stdio},
};

fn program(dir: &Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_cryptox_watch"));
    command
        .env("CRYPTOX_WATCH_DB", dir.join("watch.redb"))
        .env("CRYPTOX_STATUS_BIND", "127.0.0.1:0")
        .env("CRYPTOX_WATCH_BIND", "127.0.0.1:0")
        // Мессенджера по этому адресу нет: наблюдение должно работать и без него
        .env("CRYPTOX_WATCH_URL", "http://127.0.0.1:1")
        .env("CRYPTOX_WATCH_ADMIN_URL", "http://127.0.0.1:1")
        .env("NO_COLOR", "1")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    command
}

fn get(address: &str, path: &str) -> String {
    let mut stream = TcpStream::connect(address).unwrap();
    write!(stream, "GET {path} HTTP/1.0\r\nHost: {address}\r\n\r\n").unwrap();
    let mut reply = String::new();
    stream.read_to_string(&mut reply).unwrap();
    reply
}

fn stop(mut watch: Child) {
    if cfg!(unix) {
        // Как Ctrl+C в терминале
        let pid = watch.id().to_string();
        let sent = Command::new("kill").args(["-INT", &pid]).status().unwrap();
        assert!(sent.success());
        assert!(watch.wait().unwrap().success());
    } else {
        watch.kill().unwrap();
        watch.wait().unwrap();
    }
}

#[test]
fn the_program_serves_both_pages_without_the_messenger() {
    let dir = tempfile::tempdir().unwrap();
    let mut watch = program(dir.path()).spawn().unwrap();
    let journal = BufReader::new(watch.stdout.take().unwrap());
    let addresses: Vec<_> = journal
        .lines()
        .map(|line| line.unwrap())
        .filter_map(|line| Some(line.split_once("http://")?.1.trim().to_string()))
        .take(2)
        .collect();
    assert!(get(&addresses[0], "/").contains("CryptoX, состояние сервисов"));
    assert!(get(&addresses[1], "/").contains("CryptoX, дашборд"));
    assert!(get(&addresses[0], "/healthz").ends_with("ok"));
    stop(watch);
}

#[test]
fn a_mistake_in_settings_stops_the_start() {
    let dir = tempfile::tempdir().unwrap();
    let output = program(dir.path())
        .env("CRYPTOX_STATUS_BIND", "somewhere")
        .output()
        .unwrap();
    assert!(!output.status.success());
    let reason = String::from_utf8(output.stderr).unwrap();
    assert!(reason.contains("CRYPTOX_STATUS_BIND"), "{reason}");
}

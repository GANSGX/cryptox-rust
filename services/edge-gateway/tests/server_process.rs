//! Собранная программа целиком: запуск, служебные команды и остановка.

#![allow(clippy::unwrap_used)]

use std::{
    io::{Read, Write},
    net::{SocketAddr, TcpListener, TcpStream},
    path::Path,
    process::{Child, Command, Output, Stdio},
    time::{Duration, Instant},
};

const START_LIMIT: Duration = Duration::from_secs(30);

fn program(dir: &Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_cryptox_server"));
    command
        .env("CRYPTOX_DB_PATH", dir.join("data/cryptox.redb"))
        .env("CRYPTOX_SECRETS_DIR", dir.join("keys"))
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    command
}

fn free_address() -> SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.local_addr().unwrap()
}

fn get(addr: SocketAddr, path: &str) -> std::io::Result<String> {
    let mut stream = TcpStream::connect(addr)?;
    stream.set_read_timeout(Some(Duration::from_secs(5)))?;
    write!(
        stream,
        "GET {path} HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\n\r\n"
    )?;
    let mut reply = String::new();
    stream.read_to_string(&mut reply)?;
    Ok(reply)
}

fn wait_until_ready(server: &mut Child, addr: SocketAddr) {
    let started = Instant::now();
    while !get(addr, "/healthz").is_ok_and(|reply| reply.contains("200 OK")) {
        assert!(
            server.try_wait().unwrap().is_none(),
            "сервер завершился сам"
        );
        assert!(started.elapsed() < START_LIMIT, "сервер не отвечает");
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// Просит остановиться так же, как это делает система. В Windows такой просьбы нет.
fn stop(mut server: Child) -> Output {
    if cfg!(unix) {
        let pid = server.id().to_string();
        let sent = Command::new("kill").args(["-TERM", &pid]).status().unwrap();
        assert!(sent.success());
    } else {
        server.kill().unwrap();
    }
    server.wait_with_output().unwrap()
}

#[test]
fn the_server_starts_answers_and_stops_on_request() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("data")).unwrap();
    let (public, admin) = (free_address(), free_address());
    let mut server = program(dir.path())
        .env("CRYPTOX_BIND", public.to_string())
        .env("CRYPTOX_ADMIN_BIND", admin.to_string())
        .env("CRYPTOX_ENABLE_DIAGNOSTICS", "1")
        .spawn()
        .unwrap();
    wait_until_ready(&mut server, public);
    assert!(get(admin, "/readyz").unwrap().contains("200 OK"));
    // Метрики не видны снаружи
    assert!(get(admin, "/metrics").unwrap().contains("open_sockets"));
    assert!(!get(public, "/metrics").unwrap().contains("open_sockets"));

    let output = stop(server);
    let journal = String::from_utf8_lossy(&output.stdout);
    assert!(journal.contains("сервер запущен"), "{journal}");
    if cfg!(unix) {
        assert!(output.status.success(), "{:?}", output.status);
        assert!(journal.contains("останавливаюсь"), "{journal}");
    }
}

#[test]
fn mistakes_in_settings_and_commands_are_explained() {
    let dir = tempfile::tempdir().unwrap();
    let refused = |command: &mut Command| {
        let output = command.output().unwrap();
        assert!(!output.status.success());
        String::from_utf8(output.stderr).unwrap()
    };
    let bad_address = refused(program(dir.path()).env("CRYPTOX_BIND", "somewhere"));
    assert!(bad_address.contains("CRYPTOX_BIND"), "{bad_address}");
    assert!(!refused(program(dir.path()).arg("no-such-command")).is_empty());
}

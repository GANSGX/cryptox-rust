//! Программа контролёра целиком: по коду завершения другие программы узнают о нарушении.

#![allow(clippy::unwrap_used)]

use cryptox_e2ee::AccountKeys;
use cryptox_proto::TenantId;
use cryptox_storage::EncryptedStorageEngine;
use key_log_svc::{KeyLog, KeyLogKeys};
use prost::Message;
use std::{
    io::{BufRead, BufReader, Write},
    net::TcpListener,
    path::Path,
    process::Command,
    sync::Arc,
};

const NOW: u64 = 1_790_000_000_000;

fn log_with(path: &Path, people: usize) -> KeyLog {
    let tenant = TenantId::from_parts(NOW, [7; 10]);
    let storage = EncryptedStorageEngine::open_or_create(path, &[9; 32], 64).unwrap();
    let keys = KeyLogKeys {
        signing: [1; 32].into(),
        vrf: [2; 32].into(),
    };
    let log = KeyLog::open(Arc::new(storage), tenant, keys, NOW).unwrap();
    for n in 0..people {
        let person = AccountKeys::generate(tenant, &format!("user{n}"), NOW).unwrap();
        log.publish(&[person.public().clone()], NOW).unwrap();
    }
    log
}

/// Отдает по HTTP ответы, которые готовит `reply` для номера записи.
fn serve(reply: impl Fn(u64) -> Vec<u8> + Send + 'static) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}/", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            let mut lines = BufReader::new(stream.try_clone().unwrap()).lines();
            let request = lines.next().unwrap().unwrap();
            while lines.next().is_some_and(|line| !line.unwrap().is_empty()) {}
            let path = request.split(' ').nth(1).unwrap();
            let epoch = path.strip_prefix("/key-log/audit/").unwrap();
            let body = reply(epoch.parse().unwrap());
            let size = body.len();
            write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Length: {size}\r\nConnection: close\r\n\r\n"
            )
            .unwrap();
            stream.write_all(&body).unwrap();
        }
    });
    address
}

/// Код завершения и все, что программа напечатала.
fn run(args: &[&str]) -> (Option<i32>, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_key-log-auditor"))
        .args(args)
        .output()
        .unwrap();
    let printed = [output.stdout, output.stderr].concat();
    (output.status.code(), String::from_utf8(printed).unwrap())
}

#[test]
fn exit_code_tells_an_honest_log_from_a_forged_one() {
    let dir = tempfile::tempdir().unwrap();
    let state = dir.path().join("checked.log");
    let state = state.to_str().unwrap();
    let publish = |name: &str, people| {
        let log = log_with(&dir.path().join(name), people);
        serve(move |epoch| log.audit(epoch, 8).unwrap().encode_to_vec())
    };
    let honest = publish("honest.redb", 3);
    let (code, printed) = run(&[&honest, state]);
    assert_eq!(code, Some(0), "{printed}");
    assert!(
        printed.ends_with(": 4\n") || printed.ends_with(": 4\r\n"),
        "{printed}"
    );
    assert_eq!(
        run(&[&honest, state, "--accept-generation", "5"]).0,
        Some(0)
    );

    let forged = publish("forged.redb", 6);
    assert_eq!(run(&[&forged, state]).0, Some(2));
    let garbage = serve(|_| b"junk".to_vec());
    assert_eq!(run(&[&garbage, state]).0, Some(2));
}

#[test]
fn wrong_arguments_and_a_silent_server_are_not_a_violation() {
    let dir = tempfile::tempdir().unwrap();
    let state = dir.path().join("checked.log");
    let state = state.to_str().unwrap();
    for args in [
        &[][..],
        &["http://127.0.0.1:1", state, "--unknown", "1"],
        &["http://127.0.0.1:1", state, "--accept-generation", "many"],
    ] {
        let (code, printed) = run(args);
        assert_eq!(code, Some(1));
        assert!(printed.contains("--accept-generation N"), "{printed}");
    }
    // Порт свободен, но никто на нем не отвечает
    let closed = TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap();
    assert_eq!(run(&[&format!("http://{closed}"), state]).0, Some(1));
}

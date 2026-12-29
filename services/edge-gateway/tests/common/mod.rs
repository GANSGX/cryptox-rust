//! Живой сервер, HTTP и WebSocket по TCP, отдельная cookie на пользователя.

#![allow(dead_code, clippy::expect_used, clippy::unwrap_used)]

pub mod accounts;
pub mod city_base;
pub mod device;
pub mod services;
pub mod wait;

use cryptox_e2ee::AccountKeys;
use cryptox_proto::{
    ClientWireOp, ClientWireRequestProto, ClientWireResponseProto, ClientWireWsEventProto,
};
use edge_gateway::{
    router::serve,
    secrets::ServerSecrets,
    state::{GatewayState, StateOptions, StorageOptions},
};
use prost::Message;
use std::{
    collections::HashMap,
    net::SocketAddr,
    path::Path,
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
    task::JoinHandle,
};

pub struct TestServer {
    pub addr: SocketAddr,
    /// Внутренний адрес.
    pub admin: SocketAddr,
    pub state: Arc<GatewayState>,
    pub task: JoinHandle<()>,
    cookies: Mutex<HashMap<String, String>>,
    /// Ключи, открытые на устройствах пользователей.
    pub accounts: Mutex<HashMap<String, Arc<AccountKeys>>>,
    /// Все, что клиенты отправили серверу.
    pub sent: Mutex<Vec<u8>>,
    _dir: Option<tempfile::TempDir>,
}

pub struct HttpReply {
    pub head: String,
    pub body: Vec<u8>,
}

impl HttpReply {
    pub fn status(&self) -> u16 {
        self.head.split(' ').nth(1).unwrap().parse().unwrap()
    }

    pub fn text(&self) -> String {
        format!("{}{}", self.head, String::from_utf8_lossy(&self.body))
    }

    /// Cookie сессии.
    pub fn cookie(&self) -> Option<String> {
        self.cookie_named("cryptox_session=")
    }

    pub fn device_cookie(&self) -> Option<String> {
        self.cookie_named("cryptox_device=")
    }

    fn cookie_named(&self, name: &str) -> Option<String> {
        self.head
            .lines()
            .filter_map(|l| l.strip_prefix("set-cookie: "))
            .find(|v| v.trim_start_matches("__Host-").starts_with(name))
            .map(|v| v.split(';').next().unwrap().to_string())
    }
}

pub const STORAGE_KEY: [u8; 32] = [0x5C; 32];

pub fn options(db: &Path) -> StateOptions {
    StateOptions {
        auth_attempts_per_minute: 1_000,
        registrations_per_hour: 1_000,
        min_free_bytes: 0,
        ..StateOptions::new(StorageOptions {
            path: db.to_path_buf(),
            secrets: ServerSecrets {
                storage_key: STORAGE_KEY.into(),
                service_key: [0xC5; 32].into(),
            },
        })
    }
}

/// Сервер с временной базой.
pub async fn start() -> TestServer {
    start_with(|_| {}).await
}

pub async fn start_with(change: impl FnOnce(&mut StateOptions)) -> TestServer {
    let dir = tempfile::tempdir().unwrap();
    let mut options = options(&dir.path().join("test.redb"));
    change(&mut options);
    let mut srv = launch(options).await;
    srv._dir = Some(dir);
    srv
}

/// Сервер с базой, которая переживает перезапуск.
pub async fn start_at(db: &Path) -> TestServer {
    launch(options(db)).await
}

async fn launch(options: StateOptions) -> TestServer {
    let state = GatewayState::new(services::new_gateway(), options).unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let admin_listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let admin = admin_listener.local_addr().unwrap();
    let served = Arc::clone(&state);
    let task = tokio::spawn(async move {
        let _ = serve(
            listener,
            Some(admin_listener),
            served,
            std::future::pending(),
        )
        .await;
    });
    TestServer {
        addr,
        admin,
        state,
        task,
        cookies: Mutex::default(),
        accounts: Mutex::default(),
        sent: Mutex::default(),
        _dir: None,
    }
}

pub fn request(op: ClientWireOp, caller: &str) -> ClientWireRequestProto {
    ClientWireRequestProto {
        op: op as i32,
        caller_username: caller.to_string(),
        ..ClientWireRequestProto::default()
    }
}

async fn exchange(
    addr: SocketAddr,
    method: &str,
    path: &str,
    extra_headers: &str,
    content_type: &str,
    body: &[u8],
) -> HttpReply {
    let mut s = TcpStream::connect(addr).await.unwrap();
    let host = if extra_headers.contains("Host: ") {
        ""
    } else {
        "Host: 127.0.0.1\r\n"
    };
    let head = format!(
        "{method} {path} HTTP/1.1\r\n{host}Content-Type: {content_type}\r\n{extra_headers}Content-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    s.write_all(head.as_bytes()).await.unwrap();
    s.write_all(body).await.unwrap();
    let mut buf = Vec::new();
    s.read_to_end(&mut buf).await.unwrap();
    let pos = buf.windows(4).position(|w| w == b"\r\n\r\n").unwrap() + 4;
    HttpReply {
        head: String::from_utf8_lossy(&buf[..pos]).to_string(),
        body: buf[pos..].to_vec(),
    }
}

impl TestServer {
    /// Возвращает человеку его вход после перезапуска сервера.
    pub fn keep_cookie(&self, user: &str, cookie: &str) {
        let mut cookies = self.cookies.lock().unwrap();
        cookies.insert(user.to_string(), cookie.to_string());
    }

    pub fn cookie_of(&self, user: &str) -> String {
        self.cookies
            .lock()
            .unwrap()
            .get(user)
            .cloned()
            .unwrap_or_default()
    }

    pub async fn raw(
        &self,
        method: &str,
        path: &str,
        extra_headers: &str,
        content_type: &str,
        body: &[u8],
    ) -> HttpReply {
        self.sent.lock().unwrap().extend_from_slice(body);
        exchange(self.addr, method, path, extra_headers, content_type, body).await
    }

    pub async fn admin(&self, method: &str, path: &str, body: &str) -> HttpReply {
        let kind = "application/json";
        exchange(self.admin, method, path, "", kind, body.as_bytes()).await
    }

    pub async fn admin_with(&self, headers: &str, method: &str, path: &str) -> HttpReply {
        exchange(self.admin, method, path, headers, "text/plain", b"").await
    }

    pub async fn admin_bytes(&self, path: &str, body: &[u8]) -> HttpReply {
        exchange(self.admin, "POST", path, "", "application/x-protobuf", body).await
    }

    pub async fn proto_with(&self, headers: &str, req: &ClientWireRequestProto) -> HttpReply {
        self.raw(
            "POST",
            "/rpc/v1/client-wire",
            headers,
            "application/x-protobuf",
            &req.encode_to_vec(),
        )
        .await
    }

    /// Запрос от имени `caller_username` с его cookie. Новая cookie из ответа запоминается.
    pub async fn proto(&self, req: ClientWireRequestProto) -> ClientWireResponseProto {
        let cookie = format!("Cookie: {}\r\n", self.cookie_of(&req.caller_username));
        let reply = self.proto_with(&cookie, &req).await;
        let resp = ClientWireResponseProto::decode(reply.body.as_slice()).unwrap();
        if let Some(cookie) = reply.cookie() {
            self.cookies
                .lock()
                .unwrap()
                .insert(resp.username.clone(), cookie);
        }
        resp
    }

    /// Останавливает сервер и ждет, пока соединения отпустят файл базы.
    pub async fn stop(self) {
        self.task.abort();
        let _ = self.task.await;
        let state = Arc::downgrade(&self.state);
        drop(self.state);
        drop(self.accounts);
        wait::wait_for("сервер освободит базу", || {
            (state.strong_count() == 0).then_some(())
        })
        .await;
    }

    /// Открывает WebSocket. Возвращает строку статуса и сокет.
    pub async fn ws(&self, headers: &str) -> (String, TestSocket) {
        let mut stream = TcpStream::connect(self.addr).await.unwrap();
        let head = format!(
            "GET /ws HTTP/1.1\r\nHost: 127.0.0.1\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Version: 13\r\n{headers}\r\n"
        );
        stream.write_all(head.as_bytes()).await.unwrap();
        let mut resp = Vec::new();
        while !resp.ends_with(b"\r\n\r\n") {
            resp.push(stream.read_u8().await.unwrap());
        }
        let resp = String::from_utf8_lossy(&resp).to_string();
        let status = resp.lines().next().unwrap().to_string();
        (status, TestSocket { stream })
    }

    pub async fn ws_as(&self, user: &str) -> TestSocket {
        let (status, socket) = self
            .ws(&format!("Cookie: {}\r\n", self.cookie_of(user)))
            .await;
        assert!(status.contains("101"), "сокет {user}: {status}");
        socket
    }
}

pub struct TestSocket {
    stream: TcpStream,
}

impl TestSocket {
    pub async fn send_event(&mut self, event_type: &str, sender: &str, recipient: &str) {
        let body = ClientWireWsEventProto {
            event_type: event_type.to_string(),
            sender: sender.to_string(),
            recipient: recipient.to_string(),
            ..ClientWireWsEventProto::default()
        }
        .encode_to_vec();
        assert!(body.len() < 126);
        // Нулевая маска допустима протоколом и оставляет данные без изменений
        let mut frame = vec![0x82, 0x80 | body.len() as u8, 0, 0, 0, 0];
        frame.extend(body);
        self.stream.write_all(&frame).await.unwrap();
    }

    async fn read_frame(&mut self) -> std::io::Result<(u8, Vec<u8>)> {
        let opcode = self.stream.read_u8().await? & 0x0f;
        let len = match self.stream.read_u8().await? & 0x7f {
            126 => usize::from(self.stream.read_u16().await?),
            n => usize::from(n),
        };
        let mut body = vec![0; len];
        self.stream.read_exact(&mut body).await?;
        Ok((opcode, body))
    }

    /// Собирает кадры, пока сокет не замолчит на 400 мс. `None` в конце: сервер закрыл соединение.
    pub async fn drain(&mut self) -> (Vec<ClientWireWsEventProto>, Vec<String>, bool) {
        let (mut events, mut texts) = (Vec::new(), Vec::new());
        loop {
            match tokio::time::timeout(Duration::from_millis(400), self.read_frame()).await {
                Err(_) => return (events, texts, false),
                Ok(Err(_)) | Ok(Ok((8, _))) => return (events, texts, true),
                Ok(Ok((1, body))) => texts.push(String::from_utf8(body).unwrap()),
                Ok(Ok((2, body))) => {
                    events.push(ClientWireWsEventProto::decode(body.as_slice()).unwrap());
                }
                Ok(Ok(_)) => {}
            }
        }
    }
}

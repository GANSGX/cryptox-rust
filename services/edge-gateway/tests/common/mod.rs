//! Общий тестовый клиент: живой сервер, HTTP и WebSocket по TCP, отдельная cookie на пользователя.

#![allow(dead_code, clippy::expect_used, clippy::unwrap_used)]

use auth_vault_svc::AuthVaultService;
use cryptox_core::Argon2Profile;
use cryptox_proto::{
    ClientWireOp, ClientWireRequestProto, ClientWireResponseProto, ClientWireWsEventProto,
};
use edge_gateway::{
    EdgeGateway,
    router::serve,
    state::{GatewayState, StateOptions, StorageOptions},
};
use messaging_svc::MessagingService;
use presence_receipts_svc::PresenceReceiptsService;
use prost::Message;
use std::{
    collections::HashMap, net::SocketAddr, path::Path, sync::Arc, sync::Mutex, time::Duration,
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
    task::JoinHandle,
};
use user_directory_svc::UserDirectoryService;

pub const PASSWORD: &str = "StrongPass#907";

pub struct TestServer {
    pub addr: SocketAddr,
    pub state: Arc<GatewayState>,
    pub task: JoinHandle<()>,
    cookies: Mutex<HashMap<String, String>>,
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

    pub fn cookie(&self) -> Option<String> {
        self.head
            .lines()
            .find_map(|l| l.strip_prefix("set-cookie: "))
            .map(|v| v.split(';').next().unwrap().to_string())
    }
}

pub const STORAGE_KEY: [u8; 32] = [0x5C; 32];

/// Быстрый профиль: боевой `Argon2id` замедлил бы каждый тест на секунды.
pub fn options(db: Option<&Path>, diagnostics: bool) -> StateOptions {
    StateOptions {
        storage: db.map(|path| StorageOptions {
            path: path.to_path_buf(),
            root_key: STORAGE_KEY,
        }),
        diagnostics,
        demo_accounts: true,
        password_profile: Argon2Profile::interactive_fast(),
        auth_attempts_per_minute: 1_000,
        ..StateOptions::default()
    }
}

pub fn new_gateway() -> Arc<EdgeGateway> {
    let auth = Arc::new(AuthVaultService::new());
    let verifier = auth.export_autonomous_verifier();
    Arc::new(EdgeGateway::new(
        auth,
        Arc::new(UserDirectoryService::new(verifier.clone())),
        Arc::new(PresenceReceiptsService::new(verifier.clone())),
        Arc::new(MessagingService::new(verifier)),
    ))
}

pub async fn start(db: Option<&Path>, diagnostics: bool) -> TestServer {
    start_with(options(db, diagnostics)).await
}

pub async fn start_with(options: StateOptions) -> TestServer {
    let state = GatewayState::new(new_gateway(), options).unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let served = Arc::clone(&state);
    let task = tokio::spawn(async move {
        let _ = serve(listener, served, std::future::pending()).await;
    });
    TestServer {
        addr,
        state,
        task,
        cookies: Mutex::default(),
    }
}

pub fn request(op: ClientWireOp, caller: &str) -> ClientWireRequestProto {
    ClientWireRequestProto {
        op: op as i32,
        caller_username: caller.to_string(),
        ..ClientWireRequestProto::default()
    }
}

impl TestServer {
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
        let mut s = TcpStream::connect(self.addr).await.unwrap();
        let head = format!(
            "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Type: {content_type}\r\n{extra_headers}Content-Length: {}\r\nConnection: close\r\n\r\n",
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

    /// JSON-запрос с cookie пользователя (`user` пустой: без сессии).
    pub async fn json(&self, user: &str, method: &str, path: &str, body: Option<&str>) -> String {
        let cookie = format!("Cookie: {}\r\n", self.cookie_of(user));
        self.raw(
            method,
            path,
            &cookie,
            "application/json",
            body.unwrap_or_default().as_bytes(),
        )
        .await
        .text()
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

    pub async fn login(&self, user: &str, password: &str) -> ClientWireResponseProto {
        self.proto(ClientWireRequestProto {
            password: password.to_string(),
            ..request(ClientWireOp::Login, user)
        })
        .await
    }

    pub async fn register(&self, user: &str) -> ClientWireResponseProto {
        let resp = self
            .proto(ClientWireRequestProto {
                display_name: user.to_string(),
                email: format!("{user}@mail.ru"),
                password: PASSWORD.to_string(),
                ..request(ClientWireOp::Register, user)
            })
            .await;
        assert!(resp.ok, "регистрация {user}: {}", resp.error_message);
        resp
    }

    pub async fn send(&self, from: &str, to: &str, text: &str) -> ClientWireResponseProto {
        self.proto(ClientWireRequestProto {
            peer_username: to.to_string(),
            plaintext_message: text.to_string(),
            ..request(ClientWireOp::SendChatMessage, from)
        })
        .await
    }

    pub async fn history(&self, user: &str, peer: &str) -> ClientWireResponseProto {
        self.proto(ClientWireRequestProto {
            peer_username: peer.to_string(),
            ..request(ClientWireOp::FetchChatHistory, user)
        })
        .await
    }

    /// Останавливает сервер и ждет, пока соединения отпустят файл базы.
    pub async fn stop(self) {
        self.task.abort();
        let _ = self.task.await;
        let state = Arc::downgrade(&self.state);
        drop(self.state);
        for _ in 0..200 {
            if state.strong_count() == 0 {
                return;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        panic!("сервер не освободил базу");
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

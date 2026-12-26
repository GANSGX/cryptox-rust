//! Мессенджер, хранилища и Telegram понарошку, наблюдение настоящее.

use axum::{
    Router,
    extract::{Request, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::any,
};
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    fmt::Write as _,
    sync::{Arc, Mutex},
};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use watch_svc::{api, config::Config, now_ms, watcher::Watcher};

const TOKEN: &str = "42:secret";

#[derive(Default)]
pub struct World {
    is_stopped: bool,
    are_stores_broken: bool,
    operations: HashMap<String, (u64, u64)>,
    asked: Vec<String>,
    told: Vec<String>,
}

type Shared = Arc<Mutex<World>>;

pub struct Messenger(Shared);

impl Messenger {
    /// Сколько операций удалось и не удалось с запуска.
    pub fn operations(&self, op: &str, done: u64, failed: u64) {
        let mut world = self.0.lock().unwrap();
        world.operations.insert(op.to_string(), (done, failed));
    }

    pub fn stop(&self) {
        self.0.lock().unwrap().is_stopped = true;
    }

    pub fn resume(&self) {
        self.0.lock().unwrap().is_stopped = false;
    }
}

pub struct Reply {
    pub status: u16,
    pub head: String,
    pub body: String,
}

impl Reply {
    pub fn json(&self) -> Value {
        serde_json::from_str(&self.body).unwrap()
    }
}

pub struct Stand {
    pub messenger: Messenger,
    watcher: Arc<Watcher>,
    public: String,
    admin: String,
    _dir: tempfile::TempDir,
}

fn metrics(world: &World) -> String {
    let mut text = format!(
        "cryptox_last_backup_timestamp_seconds {}\ncryptox_open_sockets 3\n",
        now_ms() / 1_000
    );
    for (op, (done, failed)) in &world.operations {
        for (outcome, count) in [("done", done), ("failed", failed)] {
            let _ = writeln!(
                text,
                "cryptox_operations_total{{op=\"{op}\",outcome=\"{outcome}\"}} {count}"
            );
        }
        for le in ["0.05", "1", "+Inf"] {
            let _ = writeln!(
                text,
                "cryptox_operation_duration_seconds_bucket{{op=\"{op}\",le=\"{le}\"}} {}",
                done + failed
            );
        }
    }
    text
}

fn attribute(key: &str, value: &str) -> Value {
    json!({ "key": key, "value": { "stringValue": value } })
}

fn found(trace_id: &str, nanos: &str) -> Value {
    json!({
        "traceID": trace_id,
        "startTimeUnixNano": "1700000000000000000",
        "spanSets": [{ "spans": [{
            "durationNanos": nanos,
            "attributes": [attribute("op", "message_send")],
        }]}],
    })
}

/// Ответы такого же вида, как у настоящих Prometheus, Loki и Tempo.
fn stored(path: &str) -> Value {
    let now = now_ms();
    if path.starts_with("/loki") {
        return json!({ "data": { "result": [{
            "stream": {
                "service_name": "cryptox",
                "severity_text": "ERROR",
                "code_filepath": r"services\edge-gateway\src\a.rs",
                "code_lineno": "12",
                "trace_id": "ab",
                "error": "нет места",
            },
            "values": [
                [format!("{}000000", now - 1_000), "ошибка записи на диск"],
                [format!("{}000000", now - 2_000), "ошибка записи на диск"],
            ],
        }]}});
    }
    if path.starts_with("/api/v1/query_range") {
        return json!({ "data": { "result": [
            { "metric": { "op": "message_send" }, "values": [[now / 1_000 / 15 * 15, "1.5"]] },
        ]}});
    }
    if path.starts_with("/api/search") {
        return json!({ "traces": [found("cd34", "2000000"), found("ab12", "9500000")] });
    }
    json!({ "trace": { "resourceSpans": [{ "scopeSpans": [{ "spans": [
        {
            "spanId": "AQ==", "name": "operation",
            "startTimeUnixNano": "1000000", "endTimeUnixNano": "9000000",
            "attributes": [attribute("op", "message_send"), attribute("outcome", "done")],
        },
        {
            "spanId": "Ag==", "parentSpanId": "AQ==", "name": "work",
            "startTimeUnixNano": "2000000", "endTimeUnixNano": "8000000",
        },
    ]}]}]}})
}

async fn answer(State(world): State<Shared>, req: Request) -> Response {
    let path = req.uri().to_string();
    let body = axum::body::to_bytes(req.into_body(), 1 << 20)
        .await
        .unwrap();
    let mut world = world.lock().unwrap();
    if path == format!("/bot{TOKEN}/sendMessage") {
        let body: Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(body["chat_id"], "7");
        world.told.push(body["text"].as_str().unwrap().to_string());
        return "{}".into_response();
    }
    let is_messenger = path == "/" || path == "/metrics";
    if (is_messenger && world.is_stopped) || (!is_messenger && world.are_stores_broken) {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }
    if path == "/metrics" {
        return metrics(&world).into_response();
    }
    if is_messenger {
        return "страница".into_response();
    }
    let reply = stored(&path).to_string();
    world.asked.push(path);
    reply.into_response()
}

async fn serve(app: Router) -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap().to_string();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    address
}

pub async fn start() -> Stand {
    Stand::start(true).await
}

impl Stand {
    pub async fn without_stores() -> Self {
        Self::start(false).await
    }

    async fn start(has_stores: bool) -> Self {
        let world = Shared::default();
        let app = Router::new().fallback(any(answer));
        let fake = format!("http://{}", serve(app.with_state(Arc::clone(&world))).await);
        let dir = tempfile::tempdir().unwrap();
        let checks = dir.path().join("result.json");
        std::fs::write(&checks, r#"{"at_ms":1,"steps":[{"title":"сервер"}]}"#).unwrap();
        let config = Config::load(|name| match name {
            "CRYPTOX_WATCH_URL" | "CRYPTOX_WATCH_ADMIN_URL" | "CRYPTOX_TELEGRAM_API" => {
                Some(fake.clone())
            }
            "CRYPTOX_PROMETHEUS_URL" | "CRYPTOX_LOKI_URL" | "CRYPTOX_TEMPO_URL" => {
                has_stores.then(|| fake.clone())
            }
            "CRYPTOX_TELEGRAM_TOKEN" => Some(TOKEN.to_string()),
            "CRYPTOX_TELEGRAM_CHAT" => Some("7".to_string()),
            "CRYPTOX_WATCH_HOSTS" => Some("watch.example".to_string()),
            "CRYPTOX_WATCH_DB" => Some(dir.path().join("watch.redb").display().to_string()),
            "CRYPTOX_CHECKS_FILE" => Some(checks.display().to_string()),
            _ => None,
        });
        let watcher = Watcher::new(config.unwrap()).unwrap();
        Self {
            messenger: Messenger(world),
            public: serve(api::public_router(Arc::clone(&watcher))).await,
            admin: serve(api::admin_router(Arc::clone(&watcher))).await,
            watcher,
            _dir: dir,
        }
    }

    /// Одна проверка, как будто сейчас `at_ms`.
    pub async fn check(&self, at_ms: u64) {
        let watcher = Arc::clone(&self.watcher);
        let done = tokio::task::spawn_blocking(move || {
            watcher.check(at_ms);
            watcher.alert(at_ms);
        });
        done.await.unwrap();
    }

    /// Запускает постоянные проверки, как это делает программа.
    pub fn run(&self) {
        tokio::spawn(Arc::clone(&self.watcher).run());
    }

    pub fn break_stores(&self) {
        self.messenger.0.lock().unwrap().are_stores_broken = true;
    }

    /// Все, что ушло в Telegram.
    pub fn telegram(&self) -> Vec<String> {
        self.messenger.0.lock().unwrap().told.clone()
    }

    /// Последний запрос к хранилищу.
    pub fn asked(&self, path: &str) -> String {
        let world = self.messenger.0.lock().unwrap();
        let found = world
            .asked
            .iter()
            .rev()
            .find(|asked| asked.starts_with(path));
        found.unwrap().clone()
    }

    pub async fn public(&self, path: &str) -> Reply {
        get(&self.public, path).await
    }

    pub async fn admin(&self, path: &str) -> Reply {
        get(&self.admin, path).await
    }

    /// Дашборд, открытый под другим именем.
    pub async fn admin_as(&self, host: &str, path: &str) -> Reply {
        get_as(&self.admin, host, path).await
    }
}

async fn get(address: &str, path: &str) -> Reply {
    get_as(address, address, path).await
}

async fn get_as(address: &str, host: &str, path: &str) -> Reply {
    let mut stream = tokio::net::TcpStream::connect(address).await.unwrap();
    // HTTP/1.0: тело приходит целиком, без разбивки на куски
    let request = format!("GET {path} HTTP/1.0\r\nHost: {host}\r\n\r\n");
    stream.write_all(request.as_bytes()).await.unwrap();
    let mut reply = String::new();
    stream.read_to_string(&mut reply).await.unwrap();
    let (head, body) = reply.split_once("\r\n\r\n").unwrap();
    Reply {
        status: head.split(' ').nth(1).unwrap().parse().unwrap(),
        head: head.to_string(),
        body: body.to_string(),
    }
}

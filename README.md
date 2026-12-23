<div align="center">

# 🛡️ CryptoX

**Модульный мессенджер на Rust с шифрованием сообщений, хранилища и межсервисных каналов**

[![Rust](https://img.shields.io/badge/Rust-2024_Edition-000000?style=for-the-badge&logo=rust&logoColor=white)](https://www.rust-lang.org/)
[![Tokio](https://img.shields.io/badge/Tokio-1.4x-1f2937?style=for-the-badge)](https://tokio.rs/)
[![Axum](https://img.shields.io/badge/Axum-0.8-1f2937?style=for-the-badge)](https://github.com/tokio-rs/axum)
[![Protobuf](https://img.shields.io/badge/Protobuf-v3-4285F4?style=for-the-badge&logo=google&logoColor=white)](https://protobuf.dev/)
[![React](https://img.shields.io/badge/React-19-61DAFB?style=for-the-badge&logo=react&logoColor=black)](https://react.dev/)
[![TypeScript](https://img.shields.io/badge/TypeScript-5.7-3178C6?style=for-the-badge&logo=typescript&logoColor=white)](https://www.typescriptlang.org/)
[![Tailwind](https://img.shields.io/badge/Tailwind-v4-06B6D4?style=for-the-badge&logo=tailwindcss&logoColor=white)](https://tailwindcss.com/)

![unsafe](https://img.shields.io/badge/unsafe__code-forbid-success?style=flat-square)
![clippy](https://img.shields.io/badge/clippy-0_warnings-success?style=flat-square)
![sonar](https://img.shields.io/badge/SonarQube-0_issues-success?style=flat-square)
![tests](https://img.shields.io/badge/tests-73_passing-success?style=flat-square)

</div>

---

## 📐 Архитектура

```mermaid
flowchart LR
    Web["apps/web<br/>React 19 SPA"] -- "Protobuf over HTTP<br/>/rpc/v1/client-wire" --> GW
    Web <-- "Binary WebSocket<br/>/ws" --> GW

    subgraph Edge["edge-gateway (Axum 0.8)"]
        GW["Token Verifier · Rate Limiter<br/>Circuit Breakers"]
    end

    GW -- "Zero-Trust TCP RPC" --> AUTH["auth-vault-svc"]
    GW -- "Zero-Trust TCP RPC" --> DIR["user-directory-svc"]
    GW -- "Zero-Trust TCP RPC" --> PRES["presence-receipts-svc"]
    GW -- "Zero-Trust TCP RPC" --> MSG["messaging-svc"]

    MSG --> STORE[("cryptox-storage<br/>L1 DashMap · L2 redb")]
    AUTH --> STORE
    GW --> STORE
```

## 🗂️ Структура

```text
cryptox-rust/
├── crates/
│   ├── cryptox-proto/          Protobuf v3 схемы (prost), UUIDv7, валидация wire-кадров
│   ├── cryptox-core/           X25519 · Ed25519 · XChaCha20-Poly1305 · AES-256-GCM · Argon2id · Ratchet · CloudKeyVault
│   ├── cryptox-e2ee/           Сквозное шифрование на устройстве: MLS (RFC 9420) поверх OpenMLS
│   ├── cryptox-e2ee-wasm/      Обёртка cryptox-e2ee для браузера
│   └── cryptox-storage/        L1 DashMap + L2 redb B+Tree, шифрование на диске, Blind Index
├── services/
│   ├── auth-vault-svc/         Zero-Knowledge аутентификация (Ed25519 challenge-response), SignedSessionToken
│   ├── user-directory-svc/     Каталог публичных ключей + Key Transparency Log (BLAKE3 hash-chain)
│   ├── presence-receipts-svc/  Онлайн-статусы с TTL, водоразделы прочтения
│   ├── messaging-svc/          Маршрутизация E2EE-конвертов, дедупликация, курсорная история по UUIDv7
│   └── edge-gateway/           HTTP / WebSocket шлюз, RPC mesh, метрики, встроенный SPA
└── apps/
    └── web/                    React 19 · TypeScript · Tailwind v4 · Framer Motion · pbf
        └── src/modules/        Доменные модули UI: auth, directory, search, voice, attachments, messaging
```

## 🔐 Криптография

| Назначение | Примитив | Крейт |
|---|---|---|
| Подписи ключей, токенов, конвертов, RPC-кадров | **Ed25519** | `ed25519-dalek 2.1` |
| Согласование ключей | **X25519 ECDH** | `x25519-dalek 2.0` |
| Шифрование сообщений, сейфа ключей, RPC-канала | **XChaCha20-Poly1305** (192-bit nonce) | `chacha20poly1305 0.10` |
| Шифрование данных на диске | **AES-256-GCM** | `aes-gcm 0.10` |
| Вывод мастер-ключа из пароля / Recovery Key | **Argon2id** | `argon2 0.5` |
| KDF рэтчета, Blind Index, `ChannelId`, Key Transparency | **BLAKE3** | `blake3 1.6` |
| Затирание секретов в памяти | `ZeroizeOnDrop` | `zeroize 1.8` |
| Сравнение за константное время | `ConstantTimeEq` | `subtle 2.6` |

## ✅ Реализовано

<table>
<tr>
<td valign="top" width="50%">

**Ядро и бэкенд**
- Личные чаты, сообщения шифруются симметричным рэтчетом (сейчас на стороне сервера, см. «Модель доверия»)
- Вход и регистрация с Argon2id, сессии переживают перезапуск сервера
- Восстановление пароля через Recovery Key
- Облачный сейф ключей и синхронизация нового устройства
- Key Transparency Log для публичных ключей
- Персистентная история: слияние `redb` и RAM по UUIDv7
- Ответы, редактирование, удаление «для себя» и «для всех»
- Поиск по переписке за `O(log N)` по диапазону UUIDv7 с курсорной пагинацией
- Чанковое шифрованное хранилище голосовых сообщений (`voice_chunks_v1`, 32 КБ чанки, `XChaCha20-Poly1305` + `AES-256-GCM`)
- Индикатор набора и записи голосового, онлайн-статусы, отметки прочтения
- Rate limiting, Circuit Breakers, Prometheus-метрики, health-пробы

</td>
<td valign="top" width="50%">

**Клиент**
- Бинарный протокол Protobuf по HTTP и WebSocket
- Optimistic UI: отправка сообщения за 0 мс
- Голосовые сообщения: живая вейвформа, пауза/дозапись, предпрослушивание, скраббинг и скорости `1× / 1.5× / 2×`
- Группировка сообщений, разделители дат, хвостики баблов
- Контекстное меню: ответить, изменить, копировать, удалить
- Поиск в чате с выпадающим списком результатов и навигацией `↑` `↓`
- Календарь: переход к дню или фильтр по периоду
- Плавающие шапка и поле ввода, кнопка «вниз» со счётчиком
- Тёмная и светлая темы с анимированным переключением
- Пружинные анимации Framer Motion на всех интерактивных элементах

</td>
</tr>
</table>

## ⚠️ Модель доверия

Сейчас ключи пользователей и Recovery Key хранятся на сервере, и он же шифрует и расшифровывает сообщения. На диске данные зашифрованы, но работающий сервер и его администратор могут прочитать переписку. Сквозного шифрования между браузерами и forward secrecy в мессенджере пока нет.

Готовится переход на MLS (RFC 9420, библиотека OpenMLS): ключи останутся на устройствах, сервер будет передавать только шифр. Крейт `cryptox-e2ee`, передача конвертов и страница для разработки уже есть, но чат на них еще не переведен.

## 📡 Эндпоинты

| Маршрут | Описание |
|---|---|
| `GET /` | Мессенджер |
| `GET /auth` | Вход, регистрация, восстановление |
| `GET /status` | Панель состояния сервисов и Circuit Breakers |
| `POST /rpc/v1/client-wire` | Клиентский Protobuf-протокол (`application/x-protobuf`) |
| `POST /rpc/v1/protobuf` | Межсервисный Protobuf RPC, только при `CRYPTOX_ENABLE_DIAGNOSTICS=1` |
| `GET /ws` | Бинарный WebSocket событий |
| `GET /metrics` | Prometheus |
| `GET /healthz` · `GET /readyz` | Liveness / Readiness |

## 🚀 Запуск

**Требования:** Rust `1.85+`, Node `20+`, pnpm `9+`

```powershell
# Сервер
cargo run --bin cryptox_server
# → http://127.0.0.1:8080
```

<details>
<summary><b>Настройки и ключ базы</b></summary>

| Переменная | По умолчанию | Назначение |
|---|---|---|
| `CRYPTOX_BIND` | `127.0.0.1:8080` | Адрес и порт |
| `CRYPTOX_DB_PATH` | `cryptox_enterprise.redb` | Файл базы |
| `CRYPTOX_STORAGE_KEY` | нет | Ключ базы, 64 шестнадцатеричных символа |
| `CRYPTOX_STORAGE_KEY_FILE` | `<файл базы>.key` | Файл с ключом. Создается вместе с новой базой |
| `CRYPTOX_AUTH_ATTEMPTS_PER_MINUTE` | `60` | Лимит попыток входа с одного IP |
| `CRYPTOX_TRUST_PROXY` | выключено | `1`: брать IP клиента из заголовка прокси. Включайте только за своим прокси |
| `CRYPTOX_DEMO_ACCOUNTS` | выключено | `1`: создать демо-аккаунты |
| `CRYPTOX_ENABLE_E2EE_PREVIEW` | выключено | `1`: открыть операции сквозного шифрования. Только для разработки |
| `CRYPTOX_ENABLE_DIAGNOSTICS` | выключено | `1`: открыть диагностические маршруты. Не для продакшена |

- Храните копию файла ключа отдельно от базы: без ключа базу не прочитать.
- Сервер работает по HTTP. Для доступа извне поставьте перед ним обратный прокси с HTTPS: без HTTPS браузер не даст записывать голос.
- Базы, созданные до появления файла ключа, зашифрованы постоянным ключом из старого кода (32 байта `6a`). Чтобы открыть такую базу, задайте его в `CRYPTOX_STORAGE_KEY`. Этот ключ опубликован в истории репозитория, поэтому секретным его считать нельзя.

</details>

<details>
<summary><b>Пересборка фронтенда</b></summary>

```powershell
cd apps/web
pnpm install
pnpm exec tsc --noEmit
pnpm build
Copy-Item -Force dist/index.html ../../services/edge-gateway/src/ui.html
```

SPA собирается в один файл (`vite-plugin-singlefile`) и встраивается в бинарник шлюза.

</details>

<details>
<summary><b>Сквозное шифрование: сборка и проба</b></summary>

```powershell
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version 0.2.130 --locked --root target/tools
cd apps/web
pnpm build:e2ee
pnpm dev
```

`pnpm build:e2ee` создает `src/lib/e2ee/pkg`. Без этой папки `tsc` сообщит об ошибке, на сборку мессенджера она пока не влияет. Сервер запустите с `CRYPTOX_ENABLE_E2EE_PREVIEW=1`, адрес для прокси задает `CRYPTOX_DEV_SERVER`. Два «браузера» на одном компьютере: `/dev/e2ee-probe.html` на `localhost` и на `127.0.0.1`.

</details>

<details>
<summary><b>Проверки качества</b></summary>

```powershell
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

Workspace-линты: `unsafe_code = "forbid"`, `clippy::unwrap_used = "deny"`, `clippy::expect_used = "deny"`.

</details>

---

<div align="center">
<sub>Rust 2024 · Tokio · Axum · prost · redb · React 19</sub>
</div>

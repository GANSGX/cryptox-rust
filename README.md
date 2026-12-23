<div align="center">

# 🛡️ CryptoX

**Мессенджер на Rust со сквозным шифрованием: переписку читают только собеседники**

[![Rust](https://img.shields.io/badge/Rust-2024_Edition-000000?style=for-the-badge&logo=rust&logoColor=white)](https://www.rust-lang.org/)
[![Tokio](https://img.shields.io/badge/Tokio-1.4x-1f2937?style=for-the-badge)](https://tokio.rs/)
[![Axum](https://img.shields.io/badge/Axum-0.8-1f2937?style=for-the-badge)](https://github.com/tokio-rs/axum)
[![Protobuf](https://img.shields.io/badge/Protobuf-v3-4285F4?style=for-the-badge&logo=google&logoColor=white)](https://protobuf.dev/)
[![React](https://img.shields.io/badge/React-19-61DAFB?style=for-the-badge&logo=react&logoColor=black)](https://react.dev/)
[![TypeScript](https://img.shields.io/badge/TypeScript-5.7-3178C6?style=for-the-badge&logo=typescript&logoColor=white)](https://www.typescriptlang.org/)
[![Tailwind](https://img.shields.io/badge/Tailwind-v4-06B6D4?style=for-the-badge&logo=tailwindcss&logoColor=white)](https://tailwindcss.com/)

![unsafe](https://img.shields.io/badge/unsafe__code-forbid-success?style=flat-square)
![clippy](https://img.shields.io/badge/clippy-0_warnings-success?style=flat-square)

</div>

---

## 📐 Архитектура

```mermaid
flowchart LR
    Web["apps/web<br/>React 19 SPA<br/>cryptox-e2ee (WASM)"] -- "Protobuf over HTTP<br/>/rpc/v1/client-wire" --> GW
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
│   ├── cryptox-e2ee/           Шифрование на устройстве: ключи аккаунта и чатов, пароль (OPAQUE), сообщения, файлы
│   ├── cryptox-e2ee-wasm/      Обёртка cryptox-e2ee для браузера
│   └── cryptox-storage/        L1 DashMap + L2 redb B+Tree, шифрование на диске, Blind Index
├── services/
│   ├── auth-vault-svc/         Вход без передачи пароля (OPAQUE), SignedSessionToken
│   ├── user-directory-svc/     Каталог публичных ключей + Key Transparency Log (BLAKE3 hash-chain)
│   ├── presence-receipts-svc/  Онлайн-статусы с TTL, водоразделы прочтения
│   ├── messaging-svc/          Маршрутизация E2EE-конвертов, дедупликация, курсорная история по UUIDv7
│   └── edge-gateway/           HTTP / WebSocket шлюз, RPC mesh, метрики, встроенный SPA
└── apps/
    └── web/                    React 19 · TypeScript · Tailwind v4 · Framer Motion · pbf
        └── src/modules/        Доменные модули UI: auth, directory, search, voice, attachments, messaging
```

## 🔐 Как устроено шифрование

1. **Ключи аккаунта** создаются на устройстве из одного случайного секрета. Сервер хранит этот секрет только запертым: его открывает пароль или ключ восстановления.
2. **Пароль не покидает устройство.** Вход идет по протоколу OPAQUE (RFC 9807): сервер убеждается, что пароль верный, но не видит его.
3. **У каждого чата свой ключ.** Он запечатан отдельно для обоих собеседников и меняется раз в неделю.
4. **Сообщения, голосовые и файлы** шифрует и подписывает устройство. Поиск и календарь тоже работают на устройстве.
5. **Новое устройство** после входа получает всю историю: ключи приходят из сейфа, который открывает пароль.
6. **Подмена ключей** собеседника блокирует чат. Первое знакомство можно проверить кодом безопасности в шапке чата.

| Назначение | Примитив | Крейт |
|---|---|---|
| Вход по паролю | **OPAQUE** + **Argon2id** (64 МБ, 3 прохода) | `opaque-ke` |
| Ключ чата для собеседника | **HPKE** с **X-Wing** (X25519 + ML-KEM-768, защита от квантовых компьютеров) | `hpke` |
| Сообщения, файлы, сейф | **XChaCha20-Poly1305** (192-bit nonce) | `chacha20poly1305` |
| Подписи ключей, сообщений, токенов, RPC-кадров | **Ed25519** | `ed25519-dalek` |
| Данные на диске сервера | **AES-256-GCM** | `aes-gcm` |
| Отпечатки ключей, `ChannelId`, Key Transparency | **BLAKE3** | `blake3` |
| Затирание секретов в памяти | `ZeroizeOnDrop` | `zeroize` |

## ⚠️ Модель доверия

**Сервер не может:** прочитать сообщения, файлы и названия файлов, узнать пароль, написать от чужого имени, незаметно подменить ключи знакомого собеседника.

**Сервер видит:** кто, кому и когда пишет, размер сообщений и файлов, имя, почту, время в сети.

**Ограничения, о которых нужно знать:**

- Если потерять пароль, ключ восстановления и все устройства, переписку не вернет никто.
- Кто узнал пароль или ключи аккаунта, прочитает и старую переписку: она хранится в облаке ради новых устройств. Это осознанный выбор в пользу удобства, forward secrecy здесь нет.
- При первом знакомстве ключи собеседника выдает сервер. Подмену в этот момент обнаруживает только сверка кода безопасности.
- Украденная база сервера позволяет подбирать слабые пароли. Argon2id сильно замедляет подбор, но от пароля вида `Qwerty1!` не спасет.
- В браузере код приложения выдает сам сервер. От злонамеренного владельца сервера полностью защитят только приложения для ПК и телефона.
- Независимого аудита шифрования еще не было.

## ✅ Реализовано

<table>
<tr>
<td valign="top" width="50%">

**Ядро и бэкенд**
- Личные чаты со сквозным шифрованием, история на всех устройствах
- Вход, регистрация и сброс пароля по ключу восстановления
- Сессии переживают перезапуск сервера
- Key Transparency Log для публичных ключей
- Ответы, редактирование, удаление «для себя» и «для всех»
- Голосовые сообщения, фото и файлы до 50 МБ
- Индикатор набора и записи голосового, онлайн-статусы, отметки прочтения
- Rate limiting, Circuit Breakers, Prometheus-метрики, health-пробы

</td>
<td valign="top" width="50%">

**Клиент**
- Бинарный протокол Protobuf по HTTP и WebSocket
- Сообщение появляется в ленте сразу, не дожидаясь сервера
- Голосовые: живая вейвформа, пауза и дозапись, предпрослушивание, скорости `1× / 1.5× / 2×`
- Поиск в чате и календарь: переход к дню или фильтр по периоду
- Код безопасности и блокировка чата при подмене ключей
- Тёмная и светлая темы

</td>
</tr>
</table>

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
| `CRYPTOX_ENABLE_DIAGNOSTICS` | выключено | `1`: открыть диагностические маршруты. Не для продакшена |

- Храните копию файла ключа отдельно от базы: без ключа базу не прочитать.
- Сервер работает по HTTP. Для доступа извне поставьте перед ним обратный прокси с HTTPS: без HTTPS браузер не даст записывать голос.
- Аккаунты и переписка, созданные до сквозного шифрования, не переносятся: начните с новой базы.

</details>

<details>
<summary><b>Пересборка фронтенда</b></summary>

Модуль шифрования собирается первым: без него не пройдет проверка типов.

```powershell
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version 0.2.130 --locked --root target/tools
cd apps/web
pnpm install
pnpm build:e2ee
pnpm exec tsc --noEmit
pnpm build
Copy-Item -Force dist/index.html ../../services/edge-gateway/src/ui.html
```

SPA собирается в один файл (`vite-plugin-singlefile`) и встраивается в бинарник шлюза вместе с модулем шифрования. Для разработки запустите сервер и `pnpm dev`. Адрес сервера задает `CRYPTOX_DEV_SERVER`.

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

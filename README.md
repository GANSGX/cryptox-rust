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

    subgraph Server["cryptox_server: один процесс"]
        GW["edge-gateway (Axum 0.8)<br/>сессии · лимиты · предохранители"]
        GW --> AUTH["auth-vault-svc"]
        GW --> DIR["user-directory-svc"]
        GW --> LOG["key-log-svc"]
        GW --> PRES["presence-receipts-svc"]
        GW --> MSG["messaging-svc"]
    end

    AUTH --> STORE[("cryptox-storage<br/>redb, каждая запись зашифрована")]
    LOG --> STORE
    MSG --> STORE
    GW --> STORE
    STORE -- "раз в сутки" --> COPY[("резервные копии")]
    AUD["key-log-auditor<br/>на чужой машине"] -- "/key-log/audit" --> GW
```

## 🗂️ Структура

```text
cryptox-rust/
├── crates/
│   ├── cryptox-proto/          Protobuf v3 схемы (prost), UUIDv7, валидация wire-кадров
│   ├── cryptox-e2ee/           Шифрование на устройстве: ключи аккаунта и чатов, пароль (OPAQUE), сообщения, файлы
│   ├── cryptox-e2ee-wasm/      Обёртка cryptox-e2ee для браузера
│   ├── cryptox-keylog/         Открытый журнал ключей: проверки, общие для сервера, приложения и контролёра
│   └── cryptox-storage/        База redb: шифрование каждой записи, файлы, резервные копии
├── services/
│   ├── auth-vault-svc/         Вход без передачи пароля (OPAQUE), SignedSessionToken
│   ├── user-directory-svc/     Поиск людей и их открытые ключи
│   ├── key-log-svc/            Ведет открытый журнал ключей и выдает доказательства
│   ├── presence-receipts-svc/  Онлайн-статусы с TTL, водоразделы прочтения
│   ├── messaging-svc/          Маршрутизация E2EE-конвертов, дедупликация, курсорная история по UUIDv7
│   └── edge-gateway/           HTTP и WebSocket, сессии, лимиты, метрики, копии, встроенное приложение
├── tools/
│   └── key-log-auditor/        Независимая проверка журнала ключей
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
6. **Подмена ключей** собеседника видна приложению. Ключи каждого человека записаны в открытый журнал, как в WhatsApp: приложение проверяет их само и не отправит сообщение, если запись не сходится. Человеку ничего сверять не нужно.
7. **После взлома** достаточно сбросить пароль ключом восстановления: ключи аккаунта сменятся, новые сообщения старыми ключами не открыть.

| Назначение | Примитив | Крейт |
|---|---|---|
| Вход по паролю | **OPAQUE** + **Argon2id** (64 МБ, 3 прохода) | `opaque-ke` |
| Ключ чата для собеседника | **HPKE** с **X-Wing** (X25519 + ML-KEM-768, защита от квантовых компьютеров) | `hpke` |
| Сообщения, файлы, сейф | **XChaCha20-Poly1305** (192-bit nonce) | `chacha20poly1305` |
| Подписи ключей, сообщений, токенов, журнала | **Ed25519** | `ed25519-dalek` |
| Данные на диске сервера | **XChaCha20-Poly1305** | `chacha20poly1305` |
| Открытый журнал ключей | **AKD** и дерево RFC 6962 | `akd` |
| Отпечатки ключей, `ChannelId` | **BLAKE3** | `blake3` |
| Затирание секретов в памяти | `ZeroizeOnDrop` | `zeroize` |

## ⚠️ Модель доверия

**Сервер не может:** прочитать сообщения, файлы и названия файлов, узнать пароль, написать от чужого имени, незаметно подменить ключи собеседника.

**Сервер видит:** кто, кому и когда пишет, размер сообщений и файлов, имя, почту, время в сети.

**Ограничения, о которых нужно знать:**

- Если потерять пароль, ключ восстановления и все устройства, переписку не вернет никто.
- Кто узнал пароль или ключи аккаунта, прочитает и старую переписку: она хранится в облаке ради новых устройств. Это осознанный выбор в пользу удобства, forward secrecy здесь нет.
- Журнал ключей ловит подмену, если его проверяет кто-то кроме владельца сервера. Для этого есть `key-log-auditor`.
- Украденная база без ключей сервера бесполезна. Если украсть и базу, и ключи, можно подбирать слабые пароли: Argon2id сильно замедляет подбор, но от пароля вида `Qwerty1!` не спасет.
- В браузере код приложения выдает сам сервер. От злонамеренного владельца сервера полностью защитят только приложения для ПК и телефона.
- Независимого аудита шифрования еще не было.

## 📚 Документы

- [Устройство системы](docs/architecture/SYSTEM_BLUEPRINT.md) и [принятые решения](docs/architecture/adr/)
- [Библиотеки и примеры для подражания](docs/architecture/STACK_AND_REFERENCES.md)
- [Стандарты: что выполнено и чего нет](docs/standards/COMPLIANCE_MATRIX.md)
- [Рынок РФ: вопросы к юристу и планы для компаний](docs/standards/RU_ENTERPRISE_COMPLIANCE_AND_DLP.md)
- [Замеры](docs/benchmarks/README.md)
- [Правила разработки](AGENTS.md)

## ✅ Реализовано

<table>
<tr>
<td valign="top" width="50%">

**Ядро и бэкенд**
- Личные чаты со сквозным шифрованием, история на всех устройствах
- Вход, регистрация и сброс пароля по ключу восстановления
- Сессии переживают перезапуск сервера
- Открытый журнал ключей и независимая проверка
- Смена ключей аккаунта после взлома
- Ответы, редактирование, удаление «для себя» и «для всех»
- Голосовые сообщения, фото и файлы до 50 МБ
- Индикатор набора и записи голосового, онлайн-статусы, отметки прочтения
- Лимиты на каждый запрос и на место под файлы
- Резервные копии на ходу, восстановление, замена ключа базы
- Метрики Prometheus и страница состояния на внутреннем адресе

</td>
<td valign="top" width="50%">

**Клиент**
- Бинарный протокол Protobuf по HTTP и WebSocket
- Сообщение появляется в ленте сразу, не дожидаясь сервера
- Голосовые: живая вейвформа, пауза и дозапись, предпрослушивание, скорости `1× / 1.5× / 2×`
- Поиск в чате и календарь: переход к дню или фильтр по периоду
- Проверка ключей собеседника без участия человека
- Тёмная и светлая темы

</td>
</tr>
</table>

## 📡 Эндпоинты

| Маршрут | Описание |
|---|---|
| `GET /` | Мессенджер |
| `GET /auth` | Вход, регистрация, восстановление |
| `POST /rpc/v1/client-wire` | Клиентский Protobuf-протокол (`application/x-protobuf`) |
| `GET /ws` | Бинарный WebSocket событий |
| `GET /key-log/audit/{epoch}` | Данные для проверки журнала ключей |
| `GET /healthz` | Сервер отвечает |

Внутренний адрес `CRYPTOX_ADMIN_BIND`. Входа на нем нет, наружу его открывать нельзя:

| Маршрут | Описание |
|---|---|
| `GET /status` | Страница состояния |
| `GET /metrics` | Prometheus |
| `GET /healthz` · `GET /readyz` | Liveness / Readiness |
| `POST /backup` | Снять копию сейчас |

## 🚀 Запуск

**Требования:** свежий стабильный Rust (проверено на 1.100), Node `20+`, pnpm `9+`

```powershell
# Сервер
cargo run --bin cryptox_server
# → http://127.0.0.1:8080
```

<details>
<summary><b>Настройки</b></summary>

| Переменная | По умолчанию | Назначение |
|---|---|---|
| `CRYPTOX_BIND` | `127.0.0.1:8080` | Адрес и порт |
| `CRYPTOX_ADMIN_BIND` | выключено | Внутренний адрес: состояние, метрики, копия по запросу |
| `CRYPTOX_DB_PATH` | `cryptox_enterprise.redb` | Файл базы |
| `CRYPTOX_SECRETS_DIR` | `<файл базы без расширения>.secrets` | Папка с ключами сервера. Если сервер открыт в сеть, она должна лежать отдельно от базы, иначе он не запустится |
| `CRYPTOX_BACKUP_DIR` | выключено | Папка резервных копий, лучше на другом диске |
| `CRYPTOX_BACKUP_HOURS` | `24` | Как часто снимать копию |
| `CRYPTOX_BACKUP_KEEP` | `7` | Сколько копий хранить |
| `CRYPTOX_USER_STORAGE_MB` | `5120` | Место под файлы на человека |
| `CRYPTOX_AUTH_ATTEMPTS_PER_MINUTE` | `60` | Лимит попыток входа с одного IP |
| `CRYPTOX_TRUST_PROXY` | выключено | `1`: брать IP клиента из `X-Forwarded-For`. Включайте только за своим прокси |
| `CRYPTOX_ENABLE_DIAGNOSTICS` | выключено | `1`: диагностика на внутреннем адресе. Не для продакшена |

</details>

<details>
<summary><b>Сервер в интернете</b></summary>

Сам сервер работает по HTTP. Перед ним нужен обратный прокси с HTTPS: без него браузер не даст записывать голос. Прокси также отсекает медленные подключения. Он должен передавать WebSocket и заголовки `X-Forwarded-For` и `X-Forwarded-Proto`. Включите `CRYPTOX_TRUST_PROXY=1`, иначе все люди попадут под общий лимит одного адреса.

Журнал ключей проверяйте с машины, которой владелец сервера не управляет, например раз в час:

```powershell
key-log-auditor https://адрес-сервера checked.log
```

Код `0`: журнал честный. `1`: сервер недоступен. `2`: нарушение. После восстановления базы из копии начинается новое поколение журнала. Контролёр примет его только с `--accept-generation N`.

</details>

<details>
<summary><b>Копии, восстановление, замена ключа</b></summary>

Копия снимается без остановки сервера и зашифрована тем же ключом, что и база. **Папку с ключами сервера (`storage.key`, `service.key`) сохраните отдельно, а после замены ключа еще раз: без нее не открыть ни базу, ни копии.** Не кладите ее рядом с копиями.

```powershell
cryptox_server check-backup <файл>   # копия цела и открывается
cryptox_server restore <файл>        # восстановить базу
cryptox_server rotate-root-key       # заменить ключ базы
```

- Для `restore` и `rotate-root-key` остановите сервер. Команды берут те же переменные `CRYPTOX_*`, что и он.
- `restore` не перезаписывает базу: старый файл сначала переименуйте. После восстановления все входят заново. То, что написано после копии, не вернется.
- `rotate-root-key` меняет ключ и у копий в `CRYPTOX_BACKUP_DIR`. Прежний ключ остается рядом под именем `storage.key.old-N`: уберите его с сервера.
- Замена не спасает базу, которую украли вместе с прежним ключом: ту копию вор откроет. Переписка и в ней зашифрована ключами людей.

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

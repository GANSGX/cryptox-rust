# Библиотеки и примеры для подражания

## 1. У кого что взято

| Откуда | Что взято |
|---|---|
| Telegram | Удобство: вход с нового устройства сразу открывает всю историю, поиск по `@username`. Что показывать об устройстве ([описание](https://core.telegram.org/constructor/authorization)) и уведомления о входах ([описание](https://core.telegram.org/constructor/updateNewAuthorization)) |
| WhatsApp | Открытый журнал ключей на библиотеке `akd` ([описание](https://github.com/facebook/akd)) |
| Apple iMessage | Проверка ключей работает сама, без участия человека ([описание](https://security.apple.com/blog/imessage-contact-key-verification/)) |
| Signal | Предел на каждый вид запросов |
| OWASP | Метки знакомых устройств, чтобы посторонний не закрыл вход владельцу |
| etcd | Восстановление: копия не перезаписывает базу и начинает новое поколение журнала ([описание](https://etcd.io/docs/v3.7/op-guide/recovery/)) |
| HashiCorp Vault | Копии по расписанию, ключи хранятся отдельно ([описание](https://developer.hashicorp.com/vault/docs/sysadmin/snapshots/automate)) |

## 2. Сервер

| Библиотека | Зачем |
|---|---|
| `tokio`, `axum`, `tower-http` | Сеть, HTTP, WebSocket |
| `prost` | Protobuf |
| `redb` | База в одном файле с транзакциями |
| `dashmap` | Общие карты в памяти |
| `tracing` | Журнал сервера |
| `maxminddb`, `ipnet` | Место входа по адресу, сети VPN |
| `unicode-security` | Похожие буквы из разных алфавитов в именах (UTS 39) |

## 3. Шифрование

| Библиотека | Зачем |
|---|---|
| `opaque-ke` | Вход без передачи пароля |
| `argon2` | Замедление подбора пароля |
| `hpke` | Запечатывание ключей чатов, X-Wing |
| `chacha20poly1305` | Сообщения, файлы, записи на диске |
| `ed25519-dalek` | Подписи |
| `blake3` | Хэши и вывод ключей |
| `akd`, `ct-merkle` | Журнал ключей |
| `zeroize`, `subtle` | Стирание секретов из памяти, сравнение за постоянное время |

## 4. Наблюдение и проверки

| Инструмент | Зачем |
|---|---|
| `tracing`, OpenTelemetry (OTLP) | Журнал и путь каждого запроса |
| Prometheus, Loki, Tempo | Хранят цифры, журнал и пути запросов. Открывать их не нужно: всё показывает дашборд |
| `sysinfo` | Загрузка процессора, памяти и диска |
| `cargo-nextest`, `cargo-llvm-cov` | Тесты сервера и их покрытие |
| `cargo-mutants` | Портит код и смотрит, заметят ли тесты |
| Vitest, Playwright, Monocart | Тесты приложения, сценарии в браузере, общее покрытие |

## 5. Веб-приложение

React 19, TypeScript, Tailwind CSS 4, Framer Motion, `pbf` для Protobuf, Mediabunny (лицензия MPL-2.0) для обработки видео. Vite собирает всё в один файл, который встроен в сервер. Шифрование написано на Rust и собрано в WebAssembly.

## 6. От чего отказались

| Что | Почему |
|---|---|
| OpenMLS | Ключи принадлежат устройству, поэтому новое устройство не видит старую историю. См. [ADR-0002](adr/0002-account-keys-instead-of-mls.md) |
| PostgreSQL, NATS | Для одного сервера хватает встроенной базы. См. [ADR-0004](adr/0004-single-server-storage-and-backups.md) |
| Grafana, Statuspage | Ещё одно окно и чужой вид. Свой дашборд сам объясняет ошибки. См. [ADR-0005](adr/0005-observability-in-one-place.md) |
| AES-256-GCM на диске | Случайный 96-битный nonce безопасен только для ограниченного числа записей на ключ |

# Правила проекта CryptoX

CryptoX: мессенджер для всех со сквозным шифрованием и удобством Telegram. Возможности для компаний добавляются настройками и по умолчанию выключены.

Подробные правила лежат в [.agents/rules](.agents/rules), инструкции для типовых работ в [.agents/skills](.agents/skills), устройство системы в [docs/architecture/SYSTEM_BLUEPRINT.md](docs/architecture/SYSTEM_BLUEPRINT.md).

## 1. Размер файлов
- Файл `.rs`, `.ts` или `.tsx`: не больше 300–400 строк, лучше 120–320.
- Если файл подходит к 350 строкам, вынесите часть в отдельный модуль, а не дописывайте.

## 2. Где что лежит
- Шифрование и проверка ключей: `crates/cryptox-e2ee`, `crates/cryptox-keylog`. Браузер вызывает их через `crates/cryptox-e2ee-wasm`. Второй реализации на TypeScript быть не должно.
- Формат данных: `crates/cryptox-proto` и схемы в `apps/web/src/lib/proto`. Они меняются вместе.
- Операции сервера: `services/edge-gateway/src/ops`, по файлу на возможность. Диск: `crates/cryptox-storage`, по файлу на таблицу.
- Интерфейс: `apps/web/src/modules/{auth,directory,search,voice,attachments,messaging}`.

## 3. Проверки перед коммитом
- `cargo fmt --all --check`
- `cargo clippy --workspace --all-targets -- -D warnings`. В рабочем коде нет `unsafe`, `.unwrap()` и `.expect()`.
- `cargo test --workspace`
- `pnpm exec tsc --noEmit` и `pnpm test` в `apps/web`. Без вложенных тернарных операторов (`typescript:S3358`), у интерактивных элементов есть роль и клавиатура (`typescript:S6848`).
- После правок в `apps/web` или `crates/cryptox-e2ee*` пересоберите и закоммитьте `ui.html` и `e2ee.wasm`: они встроены в сервер.

## 4. Интерфейс
- Новые кнопки, окна и экраны добавляются только с согласия владельца проекта.
- Шифрование работает незаметно: человек не должен ничего сверять, настраивать или понимать.

## 5. Коммиты
- Формат Conventional Commits: `type(scope): описание`, на английском.
- Никаких `Co-Authored-By`, «Generated with» и других подписей ИИ в коммитах, запросах на слияние и файлах.
- Один коммит, одна мысль. Базы, ключи и копии в репозиторий не попадают.

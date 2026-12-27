# Команды проекта. Список с пояснениями: just

set windows-shell := ["powershell.exe", "-NoLogo", "-NoProfile", "-Command"]

[private]
default:
    @just --list --unsorted

# Проверки перед коммитом: только то, на что повлияли правки, вместе с покрытием
check:
    @node tools/dev/check.mjs

# Все проверки, даже если ничего не менялось
check-all:
    @node tools/dev/check.mjs --all

# Только быстрые проверки: стиль, типы, тесты приложения
quick:
    @node tools/dev/check.mjs --quick

# Тесты сервера. Один файл или имя: just test disk_quotas
test *filter:
    cargo nextest run --workspace {{ filter }}

# Сценарии в браузере. Один файл: just e2e voice
[working-directory: "apps/web"]
e2e *filter:
    node node_modules/@playwright/test/cli.js test {{ filter }}

# Собрать всё: модуль шифрования, страницу и сервер
build: build-web
    cargo build --release --bin cryptox_server --bin cryptox_watch

# Собрать модуль шифрования и страницу, которые встроены в сервер
[working-directory: "apps/web"]
build-web:
    node scripts/build-e2ee.mjs
    node scripts/build-pages.mjs

# Запустить сервер из исходников: приложение http://localhost:8080
[env("CRYPTOX_ADMIN_BIND", "127.0.0.1:9090")]
[env("CRYPTOX_LOGS_URL", "http://127.0.0.1:9391/otlp/v1/logs")]
[env("CRYPTOX_TRACES_URL", "http://127.0.0.1:9393/v1/traces")]
run:
    cargo run --bin cryptox_server

# Страница с мгновенным обновлением, сервер запускается отдельно: just run
[working-directory: "apps/web"]
web:
    node node_modules/vite/bin/vite.js

# Хранилища наблюдений в Docker: цифры, журнал и пути запросов
observe:
    docker compose -f ops/watch/compose.yml up -d

# Наблюдение: статус http://localhost:8090 и дашборд http://localhost:9091
[env("CRYPTOX_LOKI_URL", "http://127.0.0.1:9391")]
[env("CRYPTOX_PROMETHEUS_URL", "http://127.0.0.1:9390")]
[env("CRYPTOX_TEMPO_URL", "http://127.0.0.1:9392")]
watch:
    cargo run --bin cryptox_watch

# Живое состояние сервера в терминале
top:
    @node tools/dev/top.mjs

# Собрать список чужих библиотек и проверить их лицензии: после обновления зависимостей
licenses:
    node tools/dev/notices.mjs

# Портит код пакета и смотрит, заметят ли тесты: just mutate cryptox-e2ee
mutate package:
    cargo mutants -p {{ package }} --test-workspace=true --test-tool nextest --timeout 60 -o target

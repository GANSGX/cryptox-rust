//! Страницы статуса и дашборда. Собираются из `apps/web`.

use axum::{http::HeaderMap, response::Response};
use embedded_page::Page;
use std::sync::LazyLock;

static STATUS: LazyLock<Page> = LazyLock::new(|| Page::new(include_str!("status.html")));
static DASHBOARD: LazyLock<Page> = LazyLock::new(|| Page::new(include_str!("dashboard.html")));

pub async fn status(headers: HeaderMap) -> Response {
    STATUS.respond(&headers)
}

pub async fn dashboard(headers: HeaderMap) -> Response {
    DASHBOARD.respond(&headers)
}

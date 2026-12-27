//! Внутренние адреса отвечают только на свои имена.
//!
//! Чужая страница в браузере владельца может направить имя своего сайта на `127.0.0.1`
//! (DNS rebinding). Браузер сочтет ответ ее собственным и даст прочитать, но в заголовке `Host`
//! останется имя чужого сайта.

use axum::{
    extract::{Request, State},
    http::{StatusCode, header, uri::Authority},
    middleware::Next,
    response::{IntoResponse, Response},
};
use std::{net::IpAddr, sync::Arc};

/// Под этим именем сервер на компьютере видят программы в Docker. Зона `.internal` закрыта для
/// регистрации, поэтому сайта с таким именем быть не может.
const ALWAYS_OWN: [&str; 2] = ["localhost", "host.docker.internal"];

/// Имена, под которыми владелец открывает внутренний адрес.
#[derive(Clone, Debug, Default)]
pub struct OwnHosts(Arc<[String]>);

impl OwnHosts {
    /// `names`: имена через запятую, без порта.
    #[must_use]
    pub fn new(names: &str) -> Self {
        let names = names.split(',').map(|name| name.trim().to_lowercase());
        Self(names.filter(|name| !name.is_empty()).collect())
    }

    /// Адрес из цифр подменить нельзя: такой странице не нужен DNS.
    fn allows(&self, host: &str) -> bool {
        let Ok(authority) = host.parse::<Authority>() else {
            return false;
        };
        let name = authority.host().to_ascii_lowercase();
        let address = name.trim_start_matches('[').trim_end_matches(']');
        address.parse::<IpAddr>().is_ok()
            || ALWAYS_OWN.contains(&name.as_str())
            || self.0.contains(&name)
    }
}

/// Слой для `axum::middleware::from_fn_with_state`. Браузер всегда присылает `Host`, поэтому
/// запрос без него пришел от программы.
pub async fn only_own_hosts(State(own): State<OwnHosts>, req: Request, next: Next) -> Response {
    let host = req.headers().get(header::HOST);
    if host.is_none_or(|host| host.to_str().is_ok_and(|host| own.allows(host))) {
        return next.run(req).await;
    }
    (
        StatusCode::MISDIRECTED_REQUEST,
        "Этот адрес не открывается под таким именем. Добавьте имя в настройки",
    )
        .into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_numbers_and_listed_names_are_own() {
        let own = OwnHosts::new(" Watch.Example.com ,, admin");
        for host in [
            "localhost",
            "LOCALHOST:9091",
            "127.0.0.1:9091",
            "[::1]:9091",
            "10.0.0.5",
            "host.docker.internal:9090",
            "watch.example.com:443",
            "admin",
        ] {
            assert!(own.allows(host), "{host}");
        }
        for host in [
            "",
            "evil.example",
            "evil.example:9091",
            "localhost.evil.example",
            "127.0.0.1.evil.example",
            "watch.example.com.evil.example",
            "evil.example@",
            "два слова",
        ] {
            assert!(!own.allows(host), "{host}");
        }
        assert!(!OwnHosts::default().allows("admin"));
    }
}

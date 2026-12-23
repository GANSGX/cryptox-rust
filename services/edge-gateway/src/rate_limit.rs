//! Ограничение попыток входа по адресу клиента.

use crate::state::GatewayState;
use axum::{
    extract::{ConnectInfo, FromRequestParts},
    http::{HeaderMap, request::Parts},
};
use dashmap::DashMap;
use std::{
    convert::Infallible,
    net::{IpAddr, SocketAddr},
    sync::Arc,
};

const WINDOW_MS: u64 = 60_000;
const MAX_TRACKED_ADDRESSES: usize = 65_536;

pub struct AttemptLimiter {
    max_attempts: u32,
    windows: DashMap<IpAddr, (u64, u32)>,
}

impl AttemptLimiter {
    #[must_use]
    pub fn per_minute(max_attempts: u32) -> Self {
        Self {
            max_attempts: max_attempts.max(1),
            windows: DashMap::new(),
        }
    }

    /// Учитывает попытку. `false`, если лимит за минуту исчерпан.
    pub fn allow(&self, addr: IpAddr, now_ms: u64) -> bool {
        if self.windows.len() >= MAX_TRACKED_ADDRESSES {
            self.windows
                .retain(|_, (start, _)| now_ms.saturating_sub(*start) < WINDOW_MS);
        }
        let mut entry = self.windows.entry(network_of(addr)).or_insert((now_ms, 0));
        let (start, used) = entry.value_mut();
        if now_ms.saturating_sub(*start) >= WINDOW_MS {
            *start = now_ms;
            *used = 0;
        }
        *used = used.saturating_add(1);
        *used <= self.max_attempts
    }
}

/// Один абонент IPv6 владеет целой сетью `/64`, поэтому считаем ее одним адресом.
fn network_of(addr: IpAddr) -> IpAddr {
    match addr {
        IpAddr::V4(_) => addr,
        IpAddr::V6(v6) => v6.to_ipv4_mapped().map_or_else(
            || {
                let mut octets = v6.octets();
                octets[8..].fill(0);
                IpAddr::from(octets)
            },
            IpAddr::V4,
        ),
    }
}

/// Адрес, с которого пришел запрос.
#[derive(Clone, Copy, Debug)]
pub struct ClientAddr(Option<IpAddr>);

impl ClientAddr {
    pub fn may_attempt(self, state: &GatewayState) -> bool {
        self.0
            .is_none_or(|addr| state.auth_limiter.allow(addr, GatewayState::now_ms()))
    }

    pub fn may_read_log(self, state: &GatewayState) -> bool {
        self.0
            .is_none_or(|addr| state.log_limiter.allow(addr, GatewayState::now_ms()))
    }
}

/// За доверенным прокси берется последний адрес `X-Forwarded-For`: его дописал сам прокси,
/// а предыдущие мог прислать клиент.
fn forwarded_addr(headers: &HeaderMap) -> Option<IpAddr> {
    headers
        .get_all("x-forwarded-for")
        .iter()
        .next_back()?
        .to_str()
        .ok()?
        .rsplit(',')
        .next()?
        .trim()
        .parse()
        .ok()
}

impl FromRequestParts<Arc<GatewayState>> for ClientAddr {
    type Rejection = Infallible;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &Arc<GatewayState>,
    ) -> Result<Self, Self::Rejection> {
        let forwarded = state
            .trust_proxy
            .then(|| forwarded_addr(&parts.headers))
            .flatten();
        let peer = parts
            .extensions
            .get::<ConnectInfo<SocketAddr>>()
            .map(|info| info.0.ip());
        Ok(Self(forwarded.or(peer)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn limit_applies_per_network_and_resets() {
        let limiter = AttemptLimiter::per_minute(2);
        let a: IpAddr = "2001:db8::1".parse().unwrap_or(IpAddr::from([0; 16]));
        let same_net: IpAddr = "2001:db8::2".parse().unwrap_or(IpAddr::from([1; 16]));
        let other = IpAddr::from([10, 0, 0, 1]);
        assert!(limiter.allow(a, 0));
        assert!(limiter.allow(same_net, 1));
        assert!(!limiter.allow(a, 2));
        assert!(limiter.allow(other, 2));
        assert!(limiter.allow(a, WINDOW_MS));
    }
}

//! Откуда подключилось устройство: примерное место по адресу и похоже ли это на VPN.
//!
//! Обе базы лежат файлами на сервере, поэтому адреса людей никуда не отправляются. Без баз
//! мессенджер работает, просто места в списке устройств не будет.

use ipnet::IpNet;
use maxminddb::{Reader, geoip2::City};
use std::{net::IpAddr, path::Path};

/// Пустое поле значит «узнать не удалось».
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Place {
    /// Код страны, например `RU`.
    pub country: String,
    /// По-русски, если в базе есть русские названия.
    pub city: String,
    pub is_local: bool,
    /// Адрес принадлежит VPN или серверу. Где на самом деле человек, узнать нельзя.
    pub is_vpn: bool,
}

#[derive(Default)]
pub struct Places {
    cities: Option<Reader<Vec<u8>>>,
    /// Сети VPN по возрастанию, без пересечений.
    vpn: Vec<(u128, u128)>,
}

/// Адреса обоих видов на одной шкале.
fn position(ip: IpAddr) -> u128 {
    match ip {
        IpAddr::V4(ip) => ip.to_ipv6_mapped().to_bits(),
        IpAddr::V6(ip) => ip.to_bits(),
    }
}

fn is_local(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(ip) => ip.is_loopback() || ip.is_private() || ip.is_link_local(),
        IpAddr::V6(ip) => ip.is_loopback() || ip.is_unique_local() || ip.is_unicast_link_local(),
    }
}

/// Сеть или одиночный адрес на строке. Пустые строки, пояснения и непонятное пропускаются.
fn read_networks(text: &str) -> Vec<(u128, u128)> {
    let mut networks: Vec<(u128, u128)> = text
        .lines()
        .map(str::trim)
        .filter_map(|line| {
            let network = line
                .parse::<IpNet>()
                .or_else(|_| line.parse::<IpAddr>().map(IpNet::from))
                .ok()?;
            Some((position(network.network()), position(network.broadcast())))
        })
        .collect();
    networks.sort_unstable();
    networks.dedup_by(|next, kept| {
        let is_inside = next.0 <= kept.1;
        if is_inside {
            kept.1 = kept.1.max(next.1);
        }
        is_inside
    });
    networks
}

impl Places {
    /// Испорченная база не мешает серверу запуститься: переписка важнее.
    #[must_use]
    pub fn open(cities: Option<&Path>, vpn: Option<&Path>) -> Self {
        let cities = cities.and_then(|path| {
            Reader::open_readfile(path)
                .inspect_err(|e| tracing::warn!(error = %e, "база городов не открыта"))
                .ok()
        });
        let vpn = vpn.map_or_else(Vec::new, |path| {
            let text = std::fs::read_to_string(path)
                .inspect_err(|e| tracing::warn!(error = %e, "список сетей VPN не открыт"))
                .unwrap_or_default();
            let networks = read_networks(&text);
            if networks.is_empty() && !text.is_empty() {
                tracing::warn!("список сетей VPN не открыт: в файле нет ни одной сети");
            }
            networks
        });
        Self { cities, vpn }
    }

    fn is_vpn(&self, ip: IpAddr) -> bool {
        let at = position(ip);
        let after = self.vpn.partition_point(|(start, _)| *start <= at);
        after > 0 && at <= self.vpn[after - 1].1
    }

    #[must_use]
    pub fn find(&self, address: &str) -> Place {
        let Ok(ip) = address.parse::<IpAddr>() else {
            return Place::default();
        };
        if is_local(ip) {
            return Place {
                is_local: true,
                ..Place::default()
            };
        }
        let found = self
            .cities
            .as_ref()
            .and_then(|base| base.lookup(ip).ok()?.decode::<City>().ok()?)
            .unwrap_or_default();
        let is_vpn = self.is_vpn(ip);
        let names = found.city.names;
        let city = names.russian.or(names.english).filter(|_| !is_vpn);
        Place {
            country: found.country.iso_code.unwrap_or_default().to_string(),
            city: city.unwrap_or_default().to_string(),
            is_local: false,
            is_vpn,
        }
    }

    /// Чья это база. Обе бесплатные разрешают показывать место только со ссылкой на них.
    #[must_use]
    pub fn source(&self) -> &'static str {
        let kind = self
            .cities
            .as_ref()
            .map(|base| &base.metadata().database_type);
        match kind {
            Some(kind) if kind.starts_with("DBIP") => "db-ip.com",
            Some(kind) if kind.starts_with("Geo") => "maxmind.com",
            _ => "",
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn networks_are_found_by_their_edges() {
        let list = "# известные VPN\n203.0.113.0/24\n\n198.51.100.7\n203.0.112.128/25\n\
                    203.0.112.0/23\n2001:db8::/32\nне сеть\n";
        let places = Places {
            cities: None,
            vpn: read_networks(list),
        };
        assert_eq!(places.vpn.len(), 3);
        for (address, is_vpn) in [
            ("203.0.112.0", true),
            ("203.0.113.255", true),
            ("203.0.111.255", false),
            ("203.0.114.0", false),
            ("198.51.100.7", true),
            ("198.51.100.8", false),
            ("2001:db8:ffff::1", true),
            ("2001:db9::", false),
            ("0.0.0.1", false),
        ] {
            assert_eq!(places.find(address).is_vpn, is_vpn, "{address}");
        }
        assert!(!Places::default().find("203.0.113.1").is_vpn);
    }

    #[test]
    fn home_and_office_networks_have_no_place() {
        let places = Places {
            cities: None,
            vpn: read_networks("0.0.0.0/0"),
        };
        for address in [
            "127.0.0.1",
            "::1",
            "192.168.1.5",
            "10.0.0.1",
            "169.254.1.1",
            "fd00::1",
            "fe80::1",
        ] {
            let place = places.find(address);
            assert!(place.is_local && !place.is_vpn, "{address}");
        }
        assert!(!places.find("203.0.113.1").is_local);
        assert_eq!(places.find(""), Place::default());
    }
}

//! Маленькая база городов в формате MaxMind DB: настоящую в репозиторий класть нельзя из-за
//! размера и лицензии.

use std::net::Ipv4Addr;

const RECORD_BITS: u16 = 24;

fn control(kind: u8, len: usize) -> u8 {
    assert!(len < 29, "длинные значения тестам не нужны");
    (kind << 5) | u8::try_from(len).unwrap()
}

fn text(value: &str) -> Vec<u8> {
    [&[control(2, value.len())], value.as_bytes()].concat()
}

fn number(value: u16) -> Vec<u8> {
    [&[control(5, 2)], &value.to_be_bytes()[..]].concat()
}

fn map(fields: &[(&str, Vec<u8>)]) -> Vec<u8> {
    let mut out = vec![control(7, fields.len())];
    for (name, value) in fields {
        out.extend(text(name));
        out.extend(value);
    }
    out
}

pub struct City {
    pub network: Ipv4Addr,
    pub bits: u8,
    pub country: &'static str,
    /// Язык и название.
    pub names: &'static [(&'static str, &'static str)],
}

impl City {
    fn record(&self) -> Vec<u8> {
        let names: Vec<_> = self.names.iter().map(|(l, n)| (*l, text(n))).collect();
        map(&[
            ("country", map(&[("iso_code", text(self.country))])),
            ("city", map(&[("names", map(&names))])),
        ])
    }
}

/// Куда ведет ветка дерева.
#[derive(Clone, Copy)]
enum Branch {
    Empty,
    Node(usize),
    Data(usize),
}

pub fn city_base(kind: &str, cities: &[City]) -> Vec<u8> {
    let mut nodes = vec![[Branch::Empty; 2]];
    let mut data = Vec::new();
    for city in cities {
        let address = u32::from(city.network);
        let mut at = 0;
        for depth in 0..city.bits {
            let side = ((address >> (31 - depth)) & 1) as usize;
            if depth + 1 == city.bits {
                nodes[at][side] = Branch::Data(data.len());
            } else if let Branch::Node(next) = nodes[at][side] {
                at = next;
            } else {
                nodes.push([Branch::Empty; 2]);
                nodes[at][side] = Branch::Node(nodes.len() - 1);
                at = nodes.len() - 1;
            }
        }
        data.extend(city.record());
    }

    let mut out = Vec::new();
    for branch in nodes.iter().flatten() {
        let value = match branch {
            Branch::Empty => nodes.len(),
            Branch::Node(next) => *next,
            Branch::Data(offset) => nodes.len() + 16 + offset,
        };
        out.extend(&u32::try_from(value).unwrap().to_be_bytes()[1..]);
    }
    out.extend([0; 16]);
    out.extend(data);
    let node_count = u32::try_from(nodes.len()).unwrap().to_be_bytes();
    // Массив и `u64` записываются двумя байтами: длина, затем вид
    out.extend(b"\xAB\xCD\xEFMaxMind.com");
    out.extend(map(&[
        ("node_count", [&[control(6, 4)], &node_count[..]].concat()),
        ("record_size", number(RECORD_BITS)),
        ("ip_version", number(4)),
        ("database_type", text(kind)),
        ("languages", vec![0, 4]),
        ("binary_format_major_version", number(2)),
        ("binary_format_minor_version", number(0)),
        ("build_epoch", vec![1, 2, 1]),
        ("description", map(&[])),
    ]));
    out
}

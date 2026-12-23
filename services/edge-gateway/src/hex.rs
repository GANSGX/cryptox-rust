//! Шестнадцатеричная запись идентификаторов.

#[must_use]
pub fn to_hex(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(char::from(HEX[usize::from(b >> 4)]));
        out.push(char::from(HEX[usize::from(b & 0x0f)]));
    }
    out
}

/// Ровно `N` байт в шестнадцатеричной записи.
#[must_use]
pub fn from_hex<const N: usize>(raw: &str) -> Option<[u8; N]> {
    let raw = raw.trim();
    if raw.len() != 2 * N || !raw.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let mut out = [0u8; N];
    for (slot, start) in out.iter_mut().zip((0..2 * N).step_by(2)) {
        *slot = u8::from_str_radix(raw.get(start..start + 2)?, 16).ok()?;
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_malformed_input_without_panicking() {
        for bad in ["", "abc", "zz", "яяяяяя", "+1+1+1+1+1+1", "0123456789"] {
            assert!(from_hex::<16>(bad).is_none(), "{bad}");
        }
        let id = [0x01, 0x90, 0xAA, 0xFF, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 7];
        assert_eq!(to_hex(&id), "0190aaff000000000000000000000007");
        assert_eq!(from_hex(&to_hex(&id)), Some(id));
    }
}

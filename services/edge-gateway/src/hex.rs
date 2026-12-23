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

fn decode_pairs(raw: &str) -> Option<Vec<u8>> {
    if !raw.len().is_multiple_of(2) || !raw.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    (0..raw.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&raw[i..i + 2], 16).ok())
        .collect()
}

#[must_use]
pub fn parse_hex_16(raw: &str) -> Option<[u8; 16]> {
    decode_pairs(raw.trim())?.try_into().ok()
}

/// Границы идентификаторов с данным началом. Старые клиенты присылают только первые 12 символов.
#[must_use]
pub fn parse_id_prefix(raw: &str) -> Option<([u8; 16], [u8; 16])> {
    let bytes = decode_pairs(raw.trim())?;
    if !(6..=16).contains(&bytes.len()) {
        return None;
    }
    let (mut lower, mut upper) = ([0u8; 16], [0xFFu8; 16]);
    lower[..bytes.len()].copy_from_slice(&bytes);
    upper[..bytes.len()].copy_from_slice(&bytes);
    Some((lower, upper))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_malformed_input_without_panicking() {
        for bad in ["", "abc", "zz", "яяяяяя", "+1+1+1+1+1+1", "0123456789"] {
            assert!(parse_id_prefix(bad).is_none(), "{bad}");
            assert!(parse_hex_16(bad).is_none(), "{bad}");
        }
        let (low, high) = parse_id_prefix("0190aabbccdd").unwrap_or_default();
        assert_eq!(to_hex(&low), "0190aabbccdd00000000000000000000");
        assert_eq!(to_hex(&high), "0190aabbccddffffffffffffffffffff");
        assert_eq!(parse_hex_16(&to_hex(&low)), Some(low));
    }
}

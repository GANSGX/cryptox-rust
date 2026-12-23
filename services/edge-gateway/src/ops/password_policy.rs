//! Требования к паролю. Те же правила показывает веб-клиент.

const MIN_CHARS: usize = 8;
/// Верхняя граница: длинная строка не должна занимать сервер вычислениями.
const MAX_BYTES: usize = 256;

pub fn validate(password: &str) -> Result<(), String> {
    check(password).map_err(str::to_string)
}

fn check(password: &str) -> Result<(), &'static str> {
    if password.chars().count() < MIN_CHARS {
        return Err("Пароль должен содержать минимум 8 символов");
    }
    if password.len() > MAX_BYTES {
        return Err("Пароль слишком длинный");
    }
    if !password.chars().any(char::is_uppercase) || !password.chars().any(char::is_lowercase) {
        return Err("Пароль должен содержать заглавные и строчные буквы");
    }
    if !password.chars().any(|c| c.is_ascii_digit()) {
        return Err("Пароль должен содержать хотя бы одну цифру");
    }
    if !password
        .chars()
        .any(|c| !c.is_alphanumeric() && !c.is_whitespace())
    {
        return Err("Пароль должен содержать хотя бы один спецсимвол (!@#$%^&* и др.)");
    }
    let bytes = password.as_bytes();
    if bytes
        .windows(2)
        .any(|w| w[0].is_ascii_digit() && w[0] == w[1])
    {
        return Err("Запрещены одинаковые цифры подряд (например, 11, 00)");
    }
    if bytes.windows(3).any(is_digit_run) {
        return Err("Запрещены идущие подряд цифры (например, 123, 321)");
    }
    Ok(())
}

fn is_digit_run(w: &[u8]) -> bool {
    w.iter().all(u8::is_ascii_digit)
        && ((w[1] == w[0] + 1 && w[2] == w[1] + 1) || (w[0] == w[1] + 1 && w[1] == w[2] + 1))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn policy_matches_the_rules_shown_to_users() {
        for good in ["StrongPass#907", "Пароль#907"] {
            assert!(validate(good).is_ok(), "{good}");
        }
        for bad in [
            "Aa#9",
            "strongpass#907",
            "STRONGPASS#907",
            "StrongPass#",
            "StrongPass907",
            "StrongPass#11",
            "StrongPass#123",
            "StrongPass#321",
        ] {
            assert!(validate(bad).is_err(), "{bad}");
        }
        assert!(validate(&format!("Aa#9{}", "x".repeat(300))).is_err());
    }
}

//! Имя, которое видят другие люди.

use unicode_security::confusable_detection::skeleton;

const MAX_CHARS: usize = 64;

/// Знаки, которые Юникод велит не показывать (`Default_Ignorable_Code_Point`), и другие
/// невидимые. Ими переворачивают текст, делают имя пустым и подделывают чужие имена.
const fn is_invisible(c: char) -> bool {
    matches!(
        c,
        '\u{AD}' | '\u{34F}' | '\u{61C}' | '\u{115F}'..='\u{1160}' | '\u{17B4}'..='\u{17B5}'
            | '\u{180B}'..='\u{180F}' | '\u{200B}'..='\u{200F}' | '\u{2028}'..='\u{202E}'
            | '\u{2060}'..='\u{206F}' | '\u{2800}' | '\u{3164}' | '\u{E000}'..='\u{F8FF}'
            | '\u{FE00}'..='\u{FE0F}' | '\u{FEFF}' | '\u{FFA0}' | '\u{FFF0}'..='\u{FFFC}'
            | '\u{1BCA0}'..='\u{1BCA3}' | '\u{1D173}'..='\u{1D17A}' | '\u{E0000}'..='\u{10FFFF}'
    )
}

/// Знаки, которые рисуются поверх предыдущего и сами по себе именем не являются.
const fn is_combining(c: char) -> bool {
    matches!(
        c,
        '\u{300}'..='\u{36F}' | '\u{483}'..='\u{489}' | '\u{1AB0}'..='\u{1AFF}'
            | '\u{1DC0}'..='\u{1DFF}' | '\u{20D0}'..='\u{20FF}' | '\u{FE20}'..='\u{FE2F}'
    )
}

/// Соединитель и вариант рисунка нужны составным эмодзи. После буквы они только прячутся.
fn is_emoji_part(c: char, previous: Option<char>) -> bool {
    matches!(c, '\u{200D}' | '\u{FE0F}')
        && previous.is_some_and(|c| {
            !c.is_alphabetic() && !c.is_whitespace() && (c == '\u{FE0F}' || !is_invisible(c))
        })
}

/// Служебные уведомления приходят от имени `CryptoX`, поэтому людям оно недоступно, даже если
/// часть букв заменить похожими или разделить пробелами.
pub fn is_reserved(name: &str) -> bool {
    let has_ours = |text: String| {
        let letters = text.chars().filter(|c| c.is_alphanumeric());
        letters.collect::<String>().contains("cryptox")
    };
    // Похожими бывают и заглавные, и строчные буквы
    has_ours(skeleton(name).collect::<String>().to_lowercase())
        || has_ours(skeleton(&name.to_lowercase()).collect())
}

/// Проверяет имя. Пустое заменяется на `username`.
pub fn parse(raw: &str, username: &str) -> Result<String, String> {
    let name = raw.trim();
    if name.is_empty() {
        return Ok(username.to_string());
    }
    if name.chars().count() > MAX_CHARS {
        return Err("Имя слишком длинное (до 64 символов)".to_string());
    }
    if is_reserved(name) {
        return Err("Это имя занято самим мессенджером".to_string());
    }
    let previous = std::iter::once(None).chain(name.chars().map(Some));
    let is_clean = name
        .chars()
        .zip(previous)
        .all(|(c, previous)| !c.is_control() && (!is_invisible(c) || is_emoji_part(c, previous)));
    let is_seen = name
        .chars()
        .any(|c| !c.is_whitespace() && !is_invisible(c) && !is_combining(c));
    // Соединитель в конце ничего не соединяет
    if is_clean && is_seen && !name.ends_with('\u{200D}') {
        Ok(name.to_string())
    } else {
        Err("В имени есть недопустимые символы".to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_is_visible_and_hides_nothing() {
        let good = [
            "Анна",
            "Jean-Luc O’Neil",
            "Zoe\u{308}",
            "田中 さくら",
            "김민준",
            "Анна \u{1F469}\u{200D}\u{1F4BB}",
            "\u{2764}\u{FE0F}\u{200D}\u{1F525}",
            "\u{DC1}\u{DCA}\u{200D}\u{DBB}\u{DD3}",
        ];
        for name in good {
            assert_eq!(parse(name, "anna").as_deref(), Ok(name));
        }
        assert_eq!(parse("  ", "anna").as_deref(), Ok("anna"));

        let hidden = [
            '\u{3164}',
            '\u{61C}',
            '\u{AD}',
            '\u{2800}',
            '\u{180E}',
            '\u{E0041}',
            '\u{200B}',
            '\u{200D}',
            '\u{200E}',
            '\u{202E}',
            '\u{2066}',
            '\u{FE0F}',
            '\u{FEFF}',
            '\u{FFA0}',
            '\u{1160}',
            '\u{E000}',
            '\u{F0000}',
            '\n',
            '\0',
        ];
        for c in hidden {
            assert!(
                parse(&format!("{c}"), "anna").is_err() || c == '\n',
                "{c:?}"
            );
            assert!(parse(&format!("Ан{c}на"), "anna").is_err(), "{c:?}");
        }
        assert!(parse("\u{301}\u{302}", "anna").is_err());
        assert!(parse("\u{1F469}\u{200D}", "anna").is_err());
        assert!(parse(&"я".repeat(65), "anna").is_err());
    }

    #[test]
    fn nobody_can_pretend_to_be_the_messenger() {
        for name in [
            "CryptoX",
            "Поддержка cryptox",
            "C r y p t o X",
            "crypt0_x",
            "\u{421}ry\u{440}t\u{43E}\u{425}",
            "\u{1D402}\u{1D42B}\u{1D432}\u{1D429}\u{1D42D}\u{1D428}\u{1D417}",
            "ＣｒｙｐｔｏＸ",
        ] {
            assert!(parse(name, "anna").is_err(), "{name}");
        }
        for name in ["Crypto", "Криптон", "Max Crypt"] {
            assert!(parse(name, "anna").is_ok(), "{name}");
        }
    }
}

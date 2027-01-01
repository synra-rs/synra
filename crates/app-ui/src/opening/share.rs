//! A share is inert text, including when its field is called "url".
//! Never forward the original link or report a parse error containing it.
use percent_encoding::percent_decode_str;

const MAX_LINK: usize = 8192;
const MAX_TEXT: usize = 4096;

pub(super) fn parse(link: &str) -> Option<String> {
    if link.len() > MAX_LINK || link.contains('#') || link.chars().any(char::is_control) {
        return None;
    }
    let (base, query) = link.split_once('?')?;
    if !base.eq_ignore_ascii_case("synra://share") && !base.eq_ignore_ascii_case("synra://share/") {
        return None;
    }
    let (key, raw) = query.split_once('=')?;
    if !matches!(key, "text" | "url") || raw.contains('&') {
        return None;
    }
    // Percent decoding alone leaves broken escapes intact. Reject them first.
    for suffix in raw.split('%').skip(1) {
        if suffix.len() < 2 || !suffix.as_bytes()[..2].iter().all(u8::is_ascii_hexdigit) {
            return None;
        }
    }
    let form = raw.replace('+', " ");
    let decoded = percent_decode_str(&form).decode_utf8().ok()?;
    let text = decoded.trim();
    ((1..=MAX_TEXT).contains(&text.len()) && safe(&decoded)).then(|| text.to_owned())
}

fn safe(text: &str) -> bool {
    !text.chars().any(|c| {
        (c.is_control() && !matches!(c, '\r' | '\n' | '\t'))
            || matches!(c, '\u{061c}' | '\u{200e}' | '\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
    })
}

pub(super) fn valid(text: &str) -> bool {
    (1..=MAX_TEXT).contains(&text.len()) && text.trim() == text && safe(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_one_form_value_once_without_opening_paths_or_urls() {
        for (query, expected) in [
            ("text=+%E4%BD%A0%E5%A5%BD+%2B+%252F+", "你好 + %2F"),
            (
                "url=https%3A%2F%2Fexample.test%2Fa%3Fa%3D1%26b%3D2",
                "https://example.test/a?a=1&b=2",
            ),
            ("text=C%3A%5Ctest.synra", r"C:\test.synra"),
            ("text=a%0Ab%09c", "a\nb\tc"),
        ] {
            assert_eq!(
                parse(&format!("SYNRA://share/?{query}")).as_deref(),
                Some(expected)
            );
        }
    }

    #[test]
    fn rejects_ambiguous_oversized_and_spoofed_content() {
        for link in [
            "synra://share",
            "https://share?text=a",
            "synra://user@share?text=a",
            "synra://share/path?text=a",
            "synra://share?text=a#b",
            "synra://share?text=+",
            "synra://share?text=a&url=b",
            "synra://share?url=a&url=b",
            "synra://share?unknown=b",
            "synra://share?text=%FF",
            "synra://share?text=%",
            "synra://share?text=a%0x",
            "synra://share?text=a%00",
            "synra://share?text=a%E2%80%AEb",
        ] {
            assert!(parse(link).is_none());
        }
        let link = |value: String| format!("synra://share?text={value}");
        assert!(parse(&link("汉".repeat(1366))).is_none());
        assert!(parse(&link("a".repeat(MAX_TEXT))).is_some());
        assert!(parse(&link("%41".repeat(2800))).is_none());
    }
}

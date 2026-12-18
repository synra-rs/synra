//! Validate the exact value that the operator will see and the adapter will receive.
use crate::ReviewAction;
use std::sync::Arc;
use url::Url;

type Content = (Arc<str>, Option<Arc<str>>);

pub(super) fn validate(action: ReviewAction, text: &str) -> Option<Content> {
    let limit = match action {
        ReviewAction::WriteClipboard => 1024,
        ReviewAction::OpenUrl => 2048,
        ReviewAction::ReadSelection => return text.is_empty().then(|| ("".into(), None)),
        ReviewAction::OpenApplication => return None,
        ReviewAction::SimulateKeys => 6,
    };
    if !single_line(text, limit) {
        return None;
    }
    match action {
        ReviewAction::WriteClipboard => Some((text.into(), None)),
        ReviewAction::OpenUrl => link(text, limit),
        ReviewAction::OpenApplication | ReviewAction::ReadSelection => None,
        ReviewAction::SimulateKeys => match text {
            "Ctrl+C" | "Ctrl+X" | "Ctrl+V" | "Ctrl+Z" | "Ctrl+Y" | "Ctrl+A" | "Ctrl+S"
            | "Ctrl+F" | "Meta+E" => Some((text.into(), None)),
            _ => None,
        },
    }
}

pub(super) fn single_line(text: &str, limit: usize) -> bool {
    !text.is_empty() && text.len() <= limit && text.trim() == text && !text.chars().any(hidden)
}

pub(super) fn hidden(c: char) -> bool {
    c.is_control()
        || matches!(c, '\u{061c}' | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}')
}

fn link(text: &str, limit: usize) -> Option<Content> {
    synra_platform::check_url(text, &synra_platform::Policies::default()).ok()?;
    let authority = text
        .strip_prefix("https://")?
        .split(['/', '?', '#'])
        .next()?;
    if authority.is_empty()
        || authority.contains(['@', '%'])
        || text.contains(['\\', '"'])
        || text.chars().any(char::is_whitespace)
    {
        return None;
    }
    let url = Url::parse(text).ok()?;
    let origin = url.origin().ascii_serialization();
    // Reject alternate host spellings (including numeric shorthand) and recovered
    // separators. Internationalized names must be entered in ASCII form.
    if !origin
        .strip_prefix("https://")?
        .eq_ignore_ascii_case(authority.strip_suffix(":443").unwrap_or(authority))
        || url.as_str().len() > limit
    {
        return None;
    }
    Some((url.as_str().into(), Some(origin.into())))
}

#[cfg(test)]
mod tests {
    use super::*;
    use ReviewAction::*;

    #[test]
    fn only_visible_bounded_single_line_text_can_be_reviewed() {
        assert!(validate(WriteClipboard, "hello 你好 ☃").is_some());
        assert!(validate(WriteClipboard, &"a".repeat(1024)).is_some());
        for text in [
            "",
            " ",
            "a\tb",
            "a\0b",
            "a\nb",
            "a\u{202e}b",
            "a\u{200b}b",
            " tail",
            "tail ",
        ] {
            assert!(validate(WriteClipboard, text).is_none());
        }
        assert!(validate(WriteClipboard, &"中".repeat(342)).is_none());
    }

    #[test]
    fn shortcut_arguments_cannot_add_keys_or_change_modifiers() {
        assert!(validate(SimulateKeys, "Ctrl+C").is_some());
        for text in [
            "Ctrl+W", "Alt+F4", "Meta+R", "ctrl+c", "Ctrl+C+V", "Ctrl+C\n",
        ] {
            assert!(validate(SimulateKeys, text).is_none());
        }
    }

    #[test]
    fn review_and_handoff_share_one_serialization() {
        let (target, origin) = validate(OpenUrl, "https://Example.COM:443/中文?q=ok#here").unwrap();
        assert_eq!(origin.as_deref(), Some("https://example.com"));
        assert_eq!(&*target, "https://example.com/%E4%B8%AD%E6%96%87?q=ok#here");
        let (_, origin) = validate(OpenUrl, "https://example.org:8443/").unwrap();
        assert_eq!(origin.as_deref(), Some("https://example.org:8443"));
    }

    #[test]
    fn malformed_or_ambiguous_links_cannot_raise_a_prompt() {
        for value in [
            "http://example.org",
            "file:///C:/notes",
            "synra://share",
            "javascript:alert(1)",
            "https:///a",
            "https://@a",
            "https://a:b@c",
            "https://a\\b",
            "https://a\nb",
            "https://a/\"",
            "https://a/\u{202e}b",
            "https://a b",
            "https://%61",
            "https://127.1",
            "https://example.com:99999",
            "https://example.com:",
        ] {
            assert!(validate(OpenUrl, value).is_none(), "{value}");
        }
        assert!(
            validate(
                OpenUrl,
                &format!("https://example.org/{}", "中".repeat(300))
            )
            .is_none()
        );
    }
}

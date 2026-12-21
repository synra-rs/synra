//! Stateless rules shared by native clients. No profile, database or network access.
use crate::{DeviceId, MAX_AUDIT_DAYS};

const BASE: &str = "synra://device";

pub fn device_link(id: DeviceId) -> String {
    format!("{BASE}?id={id}")
}

pub fn canonical_id(raw: &str) -> Option<DeviceId> {
    if raw.len() != 36 {
        return None;
    }
    let id: DeviceId = raw.parse().ok()?;
    (!id.is_nil() && id.to_string() == raw).then_some(id)
}

pub fn parse_device_link(link: &str) -> Option<DeviceId> {
    if link.len() > BASE.len() + 1 + "?id=".len() + 36 {
        return None;
    }
    let (base, raw) = link.split_once("?id=")?;
    if !base
        .strip_suffix('/')
        .unwrap_or(base)
        .eq_ignore_ascii_case(BASE)
    {
        return None;
    }
    canonical_id(raw)
}

pub const AUDIT_DIGITS: usize = MAX_AUDIT_DAYS.ilog10() as usize + 1;

pub fn audit_days(value: &str) -> Option<u32> {
    if value.len() > AUDIT_DIGITS || !value.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    value
        .parse()
        .ok()
        .filter(|n| (1..=MAX_AUDIT_DAYS).contains(n))
}

pub fn shortens_retention(current: Option<u32>, next: u32) -> bool {
    current.is_none_or(|old| old > next)
}

#[derive(Debug, PartialEq, Eq)]
pub enum NameIssue {
    Empty,
    SingleLine,
    TooLong,
}

pub fn device_name(value: &str) -> Result<String, NameIssue> {
    if value
        .chars()
        .any(|c| c.is_control() || matches!(c, '\u{2028}' | '\u{2029}'))
    {
        return Err(NameIssue::SingleLine);
    }
    synra_core::check_display_name(value).map_err(|e| match e {
        synra_core::NameError::Empty => NameIssue::Empty,
        synra_core::NameError::TooLong { .. } => NameIssue::TooLong,
        _ => NameIssue::SingleLine,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Host;

    #[test]
    fn literal_device_links_only() {
        let id = "abcdef01-2345-4678-9abc-123456789abc";
        let link = device_link(id.parse().unwrap());
        assert_eq!(parse_device_link(&link), canonical_id(id));
        assert_eq!(
            parse_device_link(&format!("SYNRA://DEVICE/?id={id}")),
            canonical_id(id)
        );
        for raw in [
            format!("{BASE}?id=00000000-0000-0000-0000-000000000000"),
            format!("{BASE}?id={}", id.to_uppercase()),
            format!("{BASE}?ID={id}"),
            format!("{BASE}//?id={id}"),
            format!("ſynra://device?id={id}"),
            format!("synra://user@device?id={id}"),
            format!("{BASE}/pair?id={id}"),
            format!("{BASE}?id=%61{}", &id[1..]),
            format!("{link}&id={id}"),
            format!("{link}&pair=true"),
            format!("{link}#pair"),
            format!("{link}\n"),
            format!("{link} "),
        ] {
            assert_eq!(parse_device_link(&raw), None, "{raw}");
        }
    }

    #[test]
    fn native_input_boundaries() {
        assert_eq!(device_name(" 桌面 ").unwrap(), "桌面");
        let edge = "x".repeat(Host::NAME_BYTES);
        assert_eq!(device_name(&format!(" {edge} ")).unwrap(), edge);
        assert_eq!(device_name(" "), Err(NameIssue::Empty));
        assert_eq!(device_name("a\u{2028}b"), Err(NameIssue::SingleLine));
        assert_eq!(
            device_name(&"界".repeat(Host::NAME_BYTES / 3 + 1)),
            Err(NameIssue::TooLong)
        );
        assert_eq!(audit_days("00001"), None);
        assert_eq!(audit_days("１"), None);
        assert_eq!(audit_days("3650"), Some(3650));
        assert!(shortens_retention(None, 1));
        assert!(!shortens_retention(Some(1), 1));
    }
}

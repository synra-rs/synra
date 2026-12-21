//! Pure, bounded projections for editors and OS deep links. No host lock.
use synra_host::rules;

#[uniffi::export]
pub fn format_device_link(id: String) -> Option<String> {
    rules::canonical_id(&id).map(rules::device_link)
}

#[uniffi::export]
pub fn parse_device_link(link: String) -> Option<String> {
    rules::parse_device_link(&link).map(|id| id.to_string())
}

#[derive(uniffi::Record)]
pub struct NameDraft {
    pub bytes: u64,
    pub issue: Option<NameProblem>,
    pub changed: bool,
}

#[derive(uniffi::Enum)]
pub enum NameProblem {
    Empty,
    SingleLine,
    TooLong,
}

#[uniffi::export]
pub fn name_draft(value: String, baseline: String) -> NameDraft {
    let result = rules::device_name(&value);
    NameDraft {
        bytes: value.trim().len() as u64,
        changed: result.as_ref().is_ok_and(|name| name != &baseline),
        issue: result.err().map(|e| match e {
            rules::NameIssue::Empty => NameProblem::Empty,
            rules::NameIssue::SingleLine => NameProblem::SingleLine,
            rules::NameIssue::TooLong => NameProblem::TooLong,
        }),
    }
}

#[derive(uniffi::Record)]
pub struct RetentionDraft {
    pub days: Option<u32>,
    pub maximum: u32,
    pub shortens: bool,
}

#[uniffi::export]
pub fn retention_draft(value: String, baseline: Option<u32>) -> RetentionDraft {
    let days = rules::audit_days(&value);
    RetentionDraft {
        days,
        maximum: synra_host::MAX_AUDIT_DAYS,
        shortens: days.is_some_and(|d| rules::shortens_retention(baseline, d)),
    }
}

#[uniffi::export]
pub fn valid_plugin_text(value: String, limit: u32) -> bool {
    synra_host::view::valid_submission(&value, limit)
}

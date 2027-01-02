//! Display metadata only. Installation and update decisions read their own authority.
use std::path::Path;

impl super::Manager {
    pub(in crate::live::plugins) fn refresh_sources(&self) {
        for cached in self.manifests.0.borrow_mut().values_mut() {
            cached.source = Default::default();
        }
    }
}

#[derive(Default)]
pub(super) struct DisplaySource(Option<(i64, String)>);

impl DisplaySource {
    pub(super) fn get(&mut self, path: &Path, revision: i64) -> Option<String> {
        if let Some((saved, label)) = &self.0
            && *saved == revision
        {
            return Some(label.clone());
        }
        // A failed read must not hide recovery or reuse another installation's label.
        self.0 = source(path).map(|label| (revision, label));
        self.0.as_ref().map(|(_, label)| label.clone())
    }
}

pub(super) fn source(path: &Path) -> Option<String> {
    let note = synra_core::install::read_document(path.join("source.json")).ok()?;
    let value: serde_json::Value = serde_json::from_str(&note).ok()?;
    if let Some(url) = value.get("registry").and_then(|v| v.as_str()) {
        return Some(if value.get("kind")?.as_str()? == "static" {
            format!("static:{url}")
        } else {
            url.to_owned()
        });
    }
    value.get("path")?.as_str().map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reuse_only_for_the_same_revision_and_retry_failed_reads() -> anyhow::Result<()> {
        let root = tempfile::tempdir()?;
        let path = root.path().join("source.json");
        let mut source = DisplaySource::default();
        std::fs::write(&path, br#"{"path":"local.synra"}"#)?;
        assert_eq!(source.get(root.path(), 1).as_deref(), Some("local.synra"));
        std::fs::write(&path, "invalid")?;
        assert_eq!(source.get(root.path(), 1).as_deref(), Some("local.synra"));
        assert!(source.get(root.path(), 2).is_none());
        std::fs::write(&path, br#"{"registry":"example","kind":"static"}"#)?;
        assert_eq!(
            source.get(root.path(), 2).as_deref(),
            Some("static:example")
        );
        Ok(())
    }
}
